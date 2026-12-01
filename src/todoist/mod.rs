mod client;
mod mutation;
mod table;

use crate::cli::{
    OutputFormat, ProjectAction, RenameArgs, TaskListArgs, TaskShortcutArgs, TaskTableArgs,
};
use crate::config::ResolvedConfig;
use crate::output::OutputContext;
use crate::task::{
    TaskClock, TaskDateFilter, TaskItem, TaskModifierSpec, TaskSortField, agenda_day_section_label,
    agenda_window_cutoff, apply_limit, parse_task_filters_on, parse_task_sort_fields,
    sort_task_items,
};
use anyhow::{Context, Result, bail, ensure};
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::BTreeMap;
use std::process::ExitCode;
use tabled::builder::Builder;
use tabled::settings::Style;

#[derive(Debug, Clone, Copy)]
pub enum AgendaKind {
    All,
    Today,
    Week,
    Overdue,
    Upcoming,
}

enum ListView {
    Flat,
    Agenda {
        today: NaiveDate,
        cutoff: Option<NaiveDate>,
    },
}

pub struct AgendaRequest {
    pub filters: Vec<String>,
    pub sort: Option<String>,
    pub limit: Option<usize>,
    pub days: Option<i64>,
    pub kind: AgendaKind,
    pub table: TaskTableArgs,
}

fn client_config(config: &ResolvedConfig) -> Result<client::TodoistClientConfig> {
    Ok(client::TodoistClientConfig {
        token: config.token()?,
        api_base_url: config.api_base_url.clone(),
        default_filter: config.default_filter.clone(),
    })
}

fn todoist_client(config: &ResolvedConfig) -> Result<client::TodoistClient> {
    Ok(client::TodoistClient::with_base_url(
        &config.api_base_url,
        config.token()?,
    ))
}

pub fn run_list(
    config: &ResolvedConfig,
    output: &OutputContext,
    args: TaskListArgs,
    clock: TaskClock,
) -> Result<ExitCode> {
    let mode = args.filters.first().map(String::as_str);
    ensure!(
        !args.archived || mode == Some("projects"),
        "--archived requires 'tt list projects'"
    );
    ensure!(
        args.since.is_none() || mode == Some("completed"),
        "--since and --until require 'tt list completed'"
    );
    if let Some(mode @ ("projects" | "tags" | "labels")) = mode {
        ensure!(
            args.project_id.is_none(),
            "--project-id is available for task lists"
        );
        return run_metadata(config, output, mode, &args.filters[1..], args.archived);
    }

    let completed = mode == Some("completed");
    let filter_args = if completed {
        &args.filters[1..]
    } else {
        &args.filters
    };
    let filters = parse_task_filters_on(filter_args, clock.today)?;
    let mut items = if completed {
        let since = args
            .since
            .context("'tt list completed' requires --since YYYY-MM-DD")?;
        ensure!(
            filters.todoist_query().is_none(),
            "Use local criteria to filter completed tasks"
        );
        todoist_client(config)?.list_completed_items(
            since,
            args.until,
            args.project_id.as_deref(),
        )?
    } else if let Some(id) = &args.project_id {
        ensure!(
            filters.todoist_query().is_none(),
            "Use local criteria with --project-id"
        );
        todoist_client(config)?.list_project_items(id)?
    } else {
        let mut client = client_config(config)?;
        if args.no_default_filter {
            client.default_filter = None;
        }
        client::list_items(&client, &filters, None)?
    };
    filters.retain_matching(&mut items, clock.today);
    let fields = parse_task_sort_fields(args.sort.as_deref().unwrap_or("date,priority"))?;
    sort_task_items(&mut items, &fields);
    render_items(
        config,
        output,
        items,
        args.limit,
        &args.table,
        ListView::Flat,
    )
}

pub fn run_project(
    config: &ResolvedConfig,
    output: &OutputContext,
    id: &str,
    action: ProjectAction,
) -> Result<ExitCode> {
    match action {
        ProjectAction::Show => {
            validate_item_id(id)?;
            let project = todoist_client(config)?.get_project(id)?;
            if output.is_text() {
                println!("Project {}: {}", project.id, project.name);
            } else {
                output.print_one(&project)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        ProjectAction::Rename(args) => run_rename(config, output, id, args, RenameKind::Project),
    }
}

pub fn run_task_rename(
    config: &ResolvedConfig,
    output: &OutputContext,
    id: &str,
    args: RenameArgs,
) -> Result<ExitCode> {
    run_rename(config, output, id, args, RenameKind::Task)
}

enum RenameKind {
    Task,
    Project,
}

fn run_rename(
    config: &ResolvedConfig,
    output: &OutputContext,
    id: &str,
    args: RenameArgs,
    kind: RenameKind,
) -> Result<ExitCode> {
    validate_item_id(id)?;
    ensure!(!args.name.trim().is_empty(), "The new name cannot be empty");
    let item_type = match kind {
        RenameKind::Task => "task",
        RenameKind::Project => "project",
    };
    if !args.dry_run {
        let client = todoist_client(config)?;
        let (updated_id, name) = match kind {
            RenameKind::Task => {
                let task = client
                    .update_task(id, &serde_json::json!({ "content": args.name }))
                    .with_context(|| format!("Renaming task {id}"))?;
                (task.id, task.content)
            }
            RenameKind::Project => {
                let project = client
                    .rename_project(id, &args.name)
                    .with_context(|| format!("Renaming project {id}"))?;
                (project.id, project.name)
            }
        };
        ensure!(
            updated_id == id && name == args.name,
            "Todoist's response did not confirm the rename of {item_type} {id}"
        );
    }
    if output.is_text() {
        let action = if args.dry_run {
            "Would rename"
        } else {
            "Renamed"
        };
        println!("{action} {item_type} {id} to {:?}", args.name);
    } else {
        #[derive(Serialize)]
        struct RenameResult<'a> {
            id: &'a str,
            name: &'a str,
            dry_run: bool,
        }
        output.print_one(&RenameResult {
            id,
            name: &args.name,
            dry_run: args.dry_run,
        })?;
    }
    Ok(ExitCode::SUCCESS)
}

fn validate_item_id(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "Expected a bare Todoist item ID"
    );
    Ok(())
}

pub fn run_agenda(
    config: &ResolvedConfig,
    output: &OutputContext,
    request: AgendaRequest,
    clock: TaskClock,
) -> Result<ExitCode> {
    let today = clock.today;
    let cutoff = request
        .days
        .map(|days| agenda_window_cutoff(today, days))
        .transpose()?;
    let shortcut = match request.kind {
        AgendaKind::All => None,
        AgendaKind::Today => Some(TaskDateFilter::Today),
        AgendaKind::Week => Some(TaskDateFilter::Week),
        AgendaKind::Overdue => Some(TaskDateFilter::Overdue),
        AgendaKind::Upcoming => Some(TaskDateFilter::Upcoming),
    };
    let filters = parse_task_filters_on(&request.filters, today)?;
    let mut items = client::list_items(
        &client_config(config)?,
        &filters,
        Some("!no date".to_string()),
    )?;
    filters.retain_matching(&mut items, today);
    if let Some(shortcut) = shortcut {
        items.retain(|item| shortcut.matches_item(item, today));
    }
    if let Some(cutoff) = cutoff {
        items.retain(|item| {
            item.is_overdue_on(today)
                || item
                    .dates()
                    .into_iter()
                    .any(|date| (today..=cutoff).contains(&date))
        });
    }
    let fields = parse_task_sort_fields(request.sort.as_deref().unwrap_or("date,priority"))?;
    sort_task_items(&mut items, &fields);
    render_items(
        config,
        output,
        items,
        request.limit,
        &request.table,
        ListView::Agenda { today, cutoff },
    )
}

pub fn run_inbox(
    config: &ResolvedConfig,
    output: &OutputContext,
    args: TaskShortcutArgs,
    clock: TaskClock,
) -> Result<ExitCode> {
    let filters = parse_task_filters_on(&args.filters, clock.today)?;
    let mut items = client::list_items(
        &client_config(config)?,
        &filters,
        Some("#Inbox".to_string()),
    )?;
    filters.retain_matching(&mut items, clock.today);
    sort_task_items(&mut items, &[TaskSortField::Priority]);
    render_items(
        config,
        output,
        items,
        args.limit,
        &args.table,
        ListView::Flat,
    )
}

pub fn run_show(config: &ResolvedConfig, output: &OutputContext, raw_id: &str) -> Result<()> {
    let id = remote_id(raw_id)?;
    let item = client::get_item(&client_config(config)?, id)?;
    if output.is_text() {
        render_text_table(
            &[item],
            &TaskTableArgs {
                line_sep: false,
                columns: None,
            },
            None,
        )?;
        Ok(())
    } else {
        output.print_one(&item)
    }
}

pub fn run_add(
    config: &ResolvedConfig,
    output: &OutputContext,
    tokens: &[String],
    clock: TaskClock,
) -> Result<ExitCode> {
    let spec = TaskModifierSpec::parse_on(tokens, clock.today)?;
    let item = mutation::add_todoist_task(&client_config(config)?, &spec)?;
    #[derive(Serialize)]
    struct Created {
        created: bool,
        item: TaskItem,
    }
    let created = Created {
        created: true,
        item,
    };
    if output.is_text() {
        println!(
            "Created Todoist task: {} (id {})",
            created.item.title, created.item.display_id
        );
    } else {
        output.print_one(&created)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn run_done(
    config: &ResolvedConfig,
    output: &OutputContext,
    raw_id: &str,
    dry_run: bool,
) -> Result<ExitCode> {
    let id = remote_id(raw_id)?;
    let result = mutation::close_todoist_task(&client_config(config)?, id, dry_run)?;
    if output.is_text() {
        if dry_run {
            println!("Would complete Todoist task {}", result.id);
        } else {
            println!("Completed Todoist task {}", result.id);
        }
    } else {
        output.print_one(&result)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn run_state(
    config: &ResolvedConfig,
    output: &OutputContext,
    raw_id: &str,
    state: &str,
    dry_run: bool,
) -> Result<ExitCode> {
    let id = remote_id(raw_id)?;
    match mutation::set_todoist_state(&client_config(config)?, id, state, dry_run)? {
        mutation::TodoistStateOutput::Done(done) => {
            if output.is_text() {
                if done.dry_run {
                    println!("Would complete Todoist task {}", done.id);
                } else {
                    println!("Completed Todoist task {}", done.id);
                }
            } else {
                output.print_one(&done)?;
            }
        }
        mutation::TodoistStateOutput::OpenDryRun { id } => {
            if output.is_text() {
                println!("Would reopen Todoist task {id}");
            } else {
                #[derive(Serialize)]
                struct DryRun<'a> {
                    id: &'a str,
                    dry_run: bool,
                }
                output.print_one(&DryRun {
                    id: &id,
                    dry_run: true,
                })?;
            }
        }
        mutation::TodoistStateOutput::Opened(item) => {
            render_changed(output, "state-open", *item)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn run_mod(
    config: &ResolvedConfig,
    output: &OutputContext,
    raw_id: &str,
    modifiers: &[String],
    clock: TaskClock,
) -> Result<ExitCode> {
    let id = remote_id(raw_id)?;
    let spec = TaskModifierSpec::parse_mod_on(modifiers, clock.today)?;
    let result = mutation::mod_todoist_task(&client_config(config)?, id, &spec)?;
    let code = if result.changed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    };
    if output.is_text() {
        if result.changed {
            if let Some(item) = result.item.as_ref() {
                println!("Task: {}", item.title);
            }
            for change in &result.changes {
                println!(
                    "{}: {} -> {}",
                    change.property,
                    change.old.as_deref().unwrap_or(""),
                    change.new.as_deref().unwrap_or("")
                );
            }
        } else {
            println!("Nothing changed");
        }
    } else {
        output.print_one(&result)?;
    }
    Ok(code)
}

pub fn run_postpone(
    config: &ResolvedConfig,
    output: &OutputContext,
    raw_id: &str,
    to: Option<&str>,
    clock: TaskClock,
) -> Result<ExitCode> {
    let id = remote_id(raw_id)?;
    let item = mutation::postpone_todoist_task(&client_config(config)?, id, to, clock)?;
    render_changed(output, "postpone", item)?;
    Ok(ExitCode::SUCCESS)
}

fn run_metadata(
    config: &ResolvedConfig,
    output: &OutputContext,
    mode: &str,
    filters: &[String],
    archived: bool,
) -> Result<ExitCode> {
    if !filters.is_empty() {
        bail!("Task metadata commands do not accept filters.");
    }
    let rows = if mode == "projects" {
        client::project_rows(&client_config(config)?, archived)?
    } else {
        client::label_rows(&client_config(config)?)?
    };
    if output.is_text() {
        for row in &rows {
            println!("{}", row.name);
        }
        println!();
        println!("Total: {} {}(s)", rows.len(), mode.trim_end_matches('s'));
    } else {
        #[derive(Serialize)]
        struct Metadata<'a> {
            total: usize,
            items: &'a [client::TaskMetadataRow],
        }
        output.print_one(&Metadata {
            total: rows.len(),
            items: &rows,
        })?;
    }
    Ok(ExitCode::SUCCESS)
}

fn render_items(
    config: &ResolvedConfig,
    output: &OutputContext,
    mut items: Vec<TaskItem>,
    limit: Option<usize>,
    table: &TaskTableArgs,
    view: ListView,
) -> Result<ExitCode> {
    let total = apply_limit(&mut items, limit);
    match output.format() {
        OutputFormat::Text => {
            match view {
                ListView::Flat => render_text_table(&items, table, config.columns(false))?,
                ListView::Agenda { today, cutoff } => {
                    render_agenda_text(&items, table, config.columns(true), today, cutoff)?;
                }
            }
            println!();
            println!("Shown: {}, Total: {total} task(s)", items.len());
        }
        OutputFormat::Json => {
            #[derive(Serialize)]
            struct List {
                total: usize,
                items: Vec<TaskItem>,
            }
            output.print_one(&List { total, items })?;
        }
        OutputFormat::Ndjson => output.print_list(&items)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn render_agenda_text(
    items: &[TaskItem],
    table: &TaskTableArgs,
    configured: Option<&[String]>,
    today: NaiveDate,
    cutoff: Option<NaiveDate>,
) -> Result<()> {
    if items.is_empty() {
        println!("No tasks found.");
        return Ok(());
    }

    let mut overdue = Vec::new();
    let mut due_today = Vec::new();
    let mut upcoming = Vec::new();
    let mut by_date = BTreeMap::<NaiveDate, Vec<&TaskItem>>::new();
    for item in items {
        if item.is_overdue_on(today) {
            overdue.push(item);
            continue;
        }
        let mut dates = item.dates();
        if let Some(cutoff) = cutoff {
            dates.dedup();
            for date in dates
                .into_iter()
                .filter(|date| (today..=cutoff).contains(date))
            {
                by_date.entry(date).or_default().push(item);
            }
        } else if dates.contains(&today) {
            due_today.push(item);
        } else {
            upcoming.push(item);
        }
    }

    let mut sections = vec![("Overdue".to_string(), overdue)];
    if cutoff.is_some() {
        sections.extend(
            by_date
                .into_iter()
                .map(|(date, items)| (agenda_day_section_label(today, date), items)),
        );
    } else {
        sections.push(("Today".to_string(), due_today));
        sections.push(("Upcoming".to_string(), upcoming));
    }
    table::render_sectioned_text_table(sections, table, configured)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Id,
    Date,
    State,
    Type,
    Prio,
    Tags,
    Project,
    Heading,
}

impl Column {
    fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "id" => Ok(Self::Id),
            "date" => Ok(Self::Date),
            "state" => Ok(Self::State),
            "type" => Ok(Self::Type),
            "prio" | "priority" => Ok(Self::Prio),
            "tags" => Ok(Self::Tags),
            "project" => Ok(Self::Project),
            "heading" | "title" => Ok(Self::Heading),
            other => bail!(
                "Unknown task column '{other}'. Use Id,Date,State,Type,Prio,Tags,Project,Heading."
            ),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Id => "Id",
            Self::Date => "Date",
            Self::State => "State",
            Self::Type => "Type",
            Self::Prio => "Prio",
            Self::Tags => "Tags",
            Self::Project => "Project",
            Self::Heading => "Heading",
        }
    }

    fn is_fixed(self) -> bool {
        matches!(
            self,
            Self::Id | Self::Date | Self::State | Self::Type | Self::Prio
        )
    }

    fn wrap_weight(self) -> usize {
        match self {
            Self::Tags => 20,
            Self::Project => 35,
            Self::Heading => 45,
            _ => 0,
        }
    }
}

fn render_text_table(
    items: &[TaskItem],
    table_options: &TaskTableArgs,
    configured: Option<&[String]>,
) -> Result<()> {
    if items.is_empty() {
        println!("No tasks found.");
        return Ok(());
    }
    let defaults = [
        Column::Id,
        Column::State,
        Column::Prio,
        Column::Tags,
        Column::Project,
        Column::Heading,
    ];
    let columns = resolve_columns(table_options.columns.as_deref(), configured, &defaults)?;
    let mut builder = Builder::new();
    builder.push_record(columns.iter().map(|column| column.name()));
    for item in items {
        builder.push_record(columns.iter().map(|column| cell(item, *column)));
    }
    let mut table = builder.build();
    if table_options.line_sep {
        table.with(Style::modern());
    } else {
        table.with(Style::rounded());
    }
    println!("{table}");
    Ok(())
}

fn resolve_columns(
    raw: Option<&str>,
    configured: Option<&[String]>,
    defaults: &[Column],
) -> Result<Vec<Column>> {
    if let Some(raw) = raw
        && !raw
            .split(',')
            .map(str::trim)
            .any(|value| value.starts_with(['+', '-']))
    {
        return apply_column_selection(raw, &[]);
    }
    let base = configured
        .map(|values| parse_column_names(values.iter().map(String::as_str)))
        .transpose()?
        .unwrap_or_else(|| defaults.to_vec());
    let Some(raw) = raw else {
        return Ok(base);
    };
    apply_column_selection(raw, &base)
}

fn parse_column_names<'a>(values: impl Iterator<Item = &'a str>) -> Result<Vec<Column>> {
    let mut columns = Vec::new();
    for value in values {
        let column = Column::parse(value)?;
        if columns.contains(&column) {
            bail!("Duplicate task column '{}'.", column.name());
        }
        columns.push(column);
    }
    if columns.is_empty() {
        bail!("Task columns must include at least one column");
    }
    Ok(columns)
}

fn apply_column_selection(raw: &str, defaults: &[Column]) -> Result<Vec<Column>> {
    let values = raw
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    if values.is_empty() {
        bail!("Task columns must include at least one column");
    }
    let adjustments = values.iter().all(|value| value.starts_with(['+', '-']));
    if values.iter().any(|value| value.starts_with(['+', '-'])) && !adjustments {
        bail!("Do not mix replacement columns with +column/-column adjustments.");
    }
    let mut columns = if adjustments {
        defaults.to_vec()
    } else {
        Vec::new()
    };
    for value in values {
        let (operation, name) = if adjustments {
            value.split_at(1)
        } else {
            ("", value)
        };
        let column = Column::parse(name)?;
        match operation {
            "+" if columns.contains(&column) => {
                bail!("Task column '{}' is already enabled.", column.name())
            }
            "+" => columns.push(column),
            "-" if !columns.contains(&column) => {
                bail!("Task column '{}' is not enabled.", column.name())
            }
            "-" => columns.retain(|candidate| *candidate != column),
            _ if columns.contains(&column) => {
                bail!("Duplicate task column '{}'.", column.name())
            }
            _ => columns.push(column),
        }
    }
    if columns.is_empty() {
        bail!("Task columns must include at least one column");
    }
    Ok(columns)
}

fn cell(item: &TaskItem, column: Column) -> String {
    match column {
        Column::Id => item.display_id.clone(),
        Column::Date => format_item_date(item),
        Column::State => item.state.as_deref().unwrap_or("").to_string(),
        Column::Type => match (item.scheduled.is_some(), item.deadline.is_some()) {
            (true, true) => "SCHED,DEADL".to_string(),
            (true, false) => "SCHED".to_string(),
            (false, true) => "DEADL".to_string(),
            (false, false) => String::new(),
        },
        Column::Prio => item
            .priority
            .map(|priority| priority.to_string())
            .unwrap_or_default(),
        Column::Tags => item.tags.join(", "),
        Column::Project => item.project.clone().unwrap_or_default(),
        Column::Heading => item.title.clone(),
    }
}

fn format_item_date(item: &TaskItem) -> String {
    let Some(raw) = item
        .scheduled
        .as_ref()
        .or(item.deadline.as_ref())
        .map(|date| date.raw.trim_matches(['<', '>']).to_string())
    else {
        return String::new();
    };
    let mut parts = raw.split_whitespace();
    let Some(date_raw) = parts.next() else {
        return raw;
    };
    let Ok(date) = NaiveDate::parse_from_str(date_raw, "%Y-%m-%d") else {
        return raw;
    };
    let time = parts
        .find(|part| part.len() >= 5 && part.as_bytes().get(2) == Some(&b':'))
        .map(|part| format!(" {}", &part[..5]))
        .unwrap_or_default();
    format!("{}{}{time}", date.format("%Y-%m-%d"), date.format(" %a"))
}

fn render_changed(output: &OutputContext, action: &'static str, item: TaskItem) -> Result<()> {
    if output.is_text() {
        println!("Task: {}", item.title);
        println!(
            "Changed todoist task (action {action}; id {})",
            item.display_id
        );
        Ok(())
    } else {
        #[derive(Serialize)]
        struct Changed {
            changed: bool,
            action: &'static str,
            item: TaskItem,
        }
        output.print_one(&Changed {
            changed: true,
            action,
            item,
        })
    }
}

fn remote_id(raw: &str) -> Result<&str> {
    if raw.is_empty() {
        bail!("Todoist task ID cannot be empty");
    }
    if raw.chars().any(char::is_whitespace) {
        bail!("Todoist task ID cannot contain whitespace");
    }
    if raw.contains(':') {
        bail!("Todoist task IDs must be bare remote IDs");
    }
    Ok(raw)
}

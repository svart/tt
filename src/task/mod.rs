mod clock;
mod common;
mod filter;
mod id;
pub(crate) mod model;
pub(crate) mod modifiers;
pub(crate) mod mutation;

pub use clock::TaskClock;
pub use common::{
    TaskSortField, agenda_day_section_label, apply_limit, parse_task_sort_fields,
    retain_agenda_window_task_items_on, sort_task_items,
};
pub use filter::{TaskFilters, parse_task_filters_on};
pub use id::TaskId;
pub use model::{
    TaskDate, TaskDateValue, TaskItem, TaskPriority, TaskSourceKind, TaskState, TaskStatus,
};
pub use modifiers::TaskModifierSpec;

use crate::cli::{Command, TaskAgendaArgs, TaskAgendaCommand, TaskShortcutArgs, TaskUpcomingArgs};
use crate::config::ResolvedConfig;
use crate::output::OutputContext;
use anyhow::{Result, bail};
use std::process::ExitCode;

pub fn run(config: &ResolvedConfig, output: &OutputContext, command: Command) -> Result<ExitCode> {
    let clock = TaskClock::now();
    match command {
        Command::List(args) => super::todoist::run_list(config, output, args, clock),
        Command::Agenda(args) => run_agenda(config, output, args, clock),
        Command::Inbox(args) => {
            super::todoist::run_inbox(config, output, args, clock)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Show(args) => {
            super::todoist::run_show(config, output, &args.id)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::State(args) => {
            super::todoist::run_state(config, output, &args.id, &args.state, args.dry_run)
        }
        Command::Done(args) => super::todoist::run_done(config, output, &args.id, args.dry_run),
        Command::Add(args) => super::todoist::run_add(config, output, &args.text, clock),
        Command::Postpone(args) => {
            super::todoist::run_postpone(config, output, &args.id, args.to.as_deref(), clock)
        }
        Command::Target(args) => run_id_first(config, output, &args, clock),
        Command::Info => unreachable!("info is handled before task dispatch"),
    }
}

fn run_agenda(
    config: &ResolvedConfig,
    output: &OutputContext,
    args: TaskAgendaArgs,
    clock: TaskClock,
) -> Result<ExitCode> {
    match args.command {
        None => super::todoist::run_agenda(
            config,
            output,
            super::todoist::AgendaRequest {
                filters: args.filters,
                sort: args.sort,
                limit: args.limit,
                days: args.days,
                kind: super::todoist::AgendaKind::All,
                table: args.table,
            },
            clock,
        ),
        Some(TaskAgendaCommand::Today(args)) => run_shortcut(
            config,
            output,
            args,
            super::todoist::AgendaKind::Today,
            clock,
        ),
        Some(TaskAgendaCommand::Week(args)) => run_shortcut(
            config,
            output,
            args,
            super::todoist::AgendaKind::Week,
            clock,
        ),
        Some(TaskAgendaCommand::Overdue(args)) => run_shortcut(
            config,
            output,
            args,
            super::todoist::AgendaKind::Overdue,
            clock,
        ),
        Some(TaskAgendaCommand::Upcoming(args)) => run_upcoming(config, output, args, clock),
    }
}

fn run_shortcut(
    config: &ResolvedConfig,
    output: &OutputContext,
    args: TaskShortcutArgs,
    kind: super::todoist::AgendaKind,
    clock: TaskClock,
) -> Result<ExitCode> {
    super::todoist::run_agenda(
        config,
        output,
        super::todoist::AgendaRequest {
            filters: args.filters,
            sort: None,
            limit: args.limit,
            days: None,
            kind,
            table: args.table,
        },
        clock,
    )
}

fn run_upcoming(
    config: &ResolvedConfig,
    output: &OutputContext,
    args: TaskUpcomingArgs,
    clock: TaskClock,
) -> Result<ExitCode> {
    super::todoist::run_agenda(
        config,
        output,
        super::todoist::AgendaRequest {
            filters: args.filters,
            sort: None,
            limit: args.limit,
            days: args.days,
            kind: super::todoist::AgendaKind::Upcoming,
            table: args.table,
        },
        clock,
    )
}

fn run_id_first(
    config: &ResolvedConfig,
    output: &OutputContext,
    args: &[String],
    clock: TaskClock,
) -> Result<ExitCode> {
    let Some((id, rest)) = args.split_first() else {
        bail!("Expected task ID and subcommand");
    };
    let Some((command, command_args)) = rest.split_first() else {
        bail!("Expected subcommand after task ID");
    };
    match command.as_str() {
        "show" if command_args.is_empty() => {
            super::todoist::run_show(config, output, id)?;
            Ok(ExitCode::SUCCESS)
        }
        "done" => {
            let dry_run = parse_dry_run(command_args)?;
            super::todoist::run_done(config, output, id, dry_run)
        }
        "state" => {
            let (state, dry_run) = parse_state(command_args)?;
            super::todoist::run_state(config, output, id, state, dry_run)
        }
        "postpone" => {
            let to = parse_to(command_args)?;
            super::todoist::run_postpone(config, output, id, to.as_deref(), clock)
        }
        "mod" if !command_args.is_empty() => {
            super::todoist::run_mod(config, output, id, command_args, clock)
        }
        "mod" => bail!("Expected at least one task modifier after task mod"),
        other => bail!(
            "Unknown task subcommand '{other}' after ID. Expected show, state, done, postpone, or mod"
        ),
    }
}

fn parse_dry_run(args: &[String]) -> Result<bool> {
    if args.iter().all(|arg| arg == "--dry-run") && args.len() <= 1 {
        Ok(!args.is_empty())
    } else {
        bail!("Unexpected argument for task done")
    }
}

fn parse_state(args: &[String]) -> Result<(&str, bool)> {
    let state = args
        .iter()
        .find(|arg| arg.as_str() != "--dry-run")
        .ok_or_else(|| anyhow::anyhow!("Expected state after task state"))?;
    if args
        .iter()
        .any(|arg| arg != state && arg.as_str() != "--dry-run")
    {
        bail!("Unexpected argument for task state");
    }
    Ok((state, args.iter().any(|arg| arg == "--dry-run")))
}

fn parse_to(args: &[String]) -> Result<Option<String>> {
    match args {
        [] => Ok(None),
        [flag, value] if flag == "--to" => Ok(Some(value.clone())),
        _ => bail!("Use task <ID> postpone [--to DATE]"),
    }
}

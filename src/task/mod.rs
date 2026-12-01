mod clock;
mod common;
mod filter;
mod id;
pub(crate) mod model;
pub(crate) mod modifiers;
pub(crate) mod mutation;

pub use clock::TaskClock;
pub use common::{
    TaskSortField, agenda_day_section_label, agenda_window_cutoff, apply_limit,
    parse_task_sort_fields, sort_task_items,
};
pub use filter::{TaskDateFilter, TaskFilters, parse_task_filters_on};
pub use id::TaskId;
pub use model::{TaskDate, TaskDateValue, TaskItem, TaskPriority, TaskState, TaskStatus};
pub use modifiers::TaskModifierSpec;

use crate::cli::{
    Command, TaskAction, TaskActionCli, TaskAgendaArgs, TaskAgendaCommand, TaskShortcutArgs,
    TaskUpcomingArgs,
};
use crate::config::ResolvedConfig;
use crate::output::OutputContext;
use anyhow::{Result, bail};
use clap::Parser;
use std::process::ExitCode;

pub fn run(config: &ResolvedConfig, output: &OutputContext, command: Command) -> Result<ExitCode> {
    let clock = TaskClock::now();
    match command {
        Command::List(args) => super::todoist::run_list(config, output, args, clock),
        Command::Agenda(args) => run_agenda(config, output, args, clock),
        Command::Inbox(args) => super::todoist::run_inbox(config, output, args, clock),
        Command::Add(args) => super::todoist::run_add(config, output, &args.text, clock),
        Command::Project { id, action } => super::todoist::run_project(config, output, &id, action),
        Command::Action(action) => run_action(config, output, action, clock),
        Command::Target(args) => run_action(config, output, parse_id_first(&args)?, clock),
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

fn parse_id_first(args: &[String]) -> Result<TaskAction> {
    let [id, action, rest @ ..] = args else {
        bail!("Expected task ID and subcommand");
    };
    if action.starts_with('-') {
        bail!("Expected a task subcommand after ID");
    }
    let argv = ["tt", action.as_str(), id.as_str()]
        .into_iter()
        .chain(rest.iter().map(String::as_str));
    Ok(TaskActionCli::try_parse_from(argv)
        .unwrap_or_else(|error| error.exit())
        .action)
}

fn run_action(
    config: &ResolvedConfig,
    output: &OutputContext,
    action: TaskAction,
    clock: TaskClock,
) -> Result<ExitCode> {
    match action {
        TaskAction::Show(args) => {
            super::todoist::run_show(config, output, &args.id)?;
            Ok(ExitCode::SUCCESS)
        }
        TaskAction::State(args) => {
            super::todoist::run_state(config, output, &args.id, &args.state, args.dry_run)
        }
        TaskAction::Done(args) => super::todoist::run_done(config, output, &args.id, args.dry_run),
        TaskAction::Postpone(args) => {
            super::todoist::run_postpone(config, output, &args.id, args.to.as_deref(), clock)
        }
        TaskAction::Rename { id, args } => {
            super::todoist::run_task_rename(config, output, &id, args)
        }
        TaskAction::Mod(args) => {
            super::todoist::run_mod(config, output, &args.id, &args.modifiers, clock)
        }
    }
}

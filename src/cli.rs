use chrono::NaiveDate;
use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
    Ndjson,
}

#[derive(Debug, Parser)]
#[command(name = "tt", version, about = "Stateless Todoist task CLI")]
pub struct Cli {
    #[arg(long, global = true, value_enum, default_value_t)]
    pub output_format: OutputFormat,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(about = "List tasks")]
    List(TaskListArgs),
    #[command(about = "Show scheduled and deadline tasks")]
    Agenda(TaskAgendaArgs),
    #[command(about = "Show inbox tasks")]
    Inbox(TaskShortcutArgs),
    #[command(about = "Add a task")]
    Add(TaskAddArgs),
    #[command(about = "Show or rename one project by ID")]
    Project {
        id: String,
        #[command(subcommand)]
        action: ProjectAction,
    },
    #[command(flatten)]
    Action(TaskAction),
    #[command(about = "Show resolved configuration without secrets")]
    Info,
    #[command(external_subcommand)]
    Target(Vec<String>),
}

#[derive(Debug, Subcommand)]
pub enum ProjectAction {
    #[command(about = "Show the project name and ID")]
    Show,
    #[command(about = "Rename the project")]
    Rename(RenameArgs),
}

#[derive(Debug, Args)]
pub struct RenameArgs {
    #[arg(value_name = "NAME")]
    pub name: String,
    #[arg(long, help = "Preview the requested name without sending a request")]
    pub dry_run: bool,
}

#[derive(Debug, Subcommand)]
pub enum TaskAction {
    #[command(about = "Show detailed task information", hide = true)]
    Show(TaskTargetArgs),
    #[command(about = "Set task state", hide = true)]
    State(TaskStateArgs),
    #[command(about = "Complete a task", hide = true)]
    Done(TaskDoneArgs),
    #[command(about = "Postpone a recurring task", hide = true)]
    Postpone(TaskPostponeArgs),
    #[command(about = "Modify a task", hide = true)]
    Mod(TaskModArgs),
    #[command(about = "Rename one task by ID", hide = true)]
    Rename {
        id: String,
        #[command(flatten)]
        args: RenameArgs,
    },
}

#[derive(Parser)]
#[command(name = "tt")]
pub struct TaskActionCli {
    #[command(subcommand)]
    pub action: TaskAction,
}

#[derive(Debug, Args, Clone)]
pub struct TaskTableArgs {
    #[arg(long, help = "Add line separators between rows")]
    pub line_sep: bool,
    #[arg(
        long,
        value_name = "COLS",
        help = "Comma-separated column names, or +/- adjustments: Id,Date,State,Type,Prio,Tags,Project,Heading"
    )]
    pub columns: Option<String>,
}

#[derive(Debug, Args)]
pub struct TaskListArgs {
    #[arg(value_name = "MODE_OR_FILTER")]
    pub filters: Vec<String>,
    #[arg(long, help = "Ignore the configured default task filter")]
    pub no_default_filter: bool,
    #[arg(long, value_name = "ID", help = "List tasks in one project by ID")]
    pub project_id: Option<String>,
    #[arg(long, help = "List archived projects with 'tt list projects'")]
    pub archived: bool,
    #[arg(
        long,
        value_name = "YYYY-MM-DD",
        help = "Start date in UTC for 'tt list completed'"
    )]
    pub since: Option<NaiveDate>,
    #[arg(
        long,
        requires = "since",
        value_name = "YYYY-MM-DD",
        help = "Exclusive UTC end date for 'tt list completed' (default: now)"
    )]
    pub until: Option<NaiveDate>,
    #[arg(long, value_name = "SORT")]
    pub sort: Option<String>,
    #[arg(long)]
    pub limit: Option<usize>,
    #[command(flatten)]
    pub table: TaskTableArgs,
}

#[derive(Debug, Args)]
pub struct TaskAgendaArgs {
    #[command(subcommand)]
    pub command: Option<TaskAgendaCommand>,
    #[arg(value_name = "FILTER")]
    pub filters: Vec<String>,
    #[arg(long, value_name = "SORT")]
    pub sort: Option<String>,
    #[arg(long)]
    pub limit: Option<usize>,
    #[arg(long, help = "Number of days from today to show, plus overdue tasks")]
    pub days: Option<i64>,
    #[command(flatten)]
    pub table: TaskTableArgs,
}

#[derive(Debug, Subcommand)]
pub enum TaskAgendaCommand {
    Today(TaskShortcutArgs),
    Week(TaskShortcutArgs),
    Overdue(TaskShortcutArgs),
    Upcoming(TaskUpcomingArgs),
}

#[derive(Debug, Args)]
pub struct TaskShortcutArgs {
    #[arg(value_name = "FILTER")]
    pub filters: Vec<String>,
    #[arg(long)]
    pub limit: Option<usize>,
    #[command(flatten)]
    pub table: TaskTableArgs,
}

#[derive(Debug, Args)]
pub struct TaskUpcomingArgs {
    #[arg(value_name = "FILTER")]
    pub filters: Vec<String>,
    #[arg(long)]
    pub days: Option<i64>,
    #[arg(long)]
    pub limit: Option<usize>,
    #[command(flatten)]
    pub table: TaskTableArgs,
}

#[derive(Debug, Args)]
pub struct TaskTargetArgs {
    pub id: String,
}

#[derive(Debug, Args)]
pub struct TaskStateArgs {
    pub id: String,
    pub state: String,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct TaskDoneArgs {
    pub id: String,
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct TaskAddArgs {
    #[arg(value_name = "TEXT_OR_MODIFIER")]
    pub text: Vec<String>,
}

#[derive(Debug, Args)]
pub struct TaskPostponeArgs {
    pub id: String,
    #[arg(long, value_name = "DATE")]
    pub to: Option<String>,
}

#[derive(Debug, Args)]
pub struct TaskModArgs {
    pub id: String,
    #[arg(required = true, value_name = "MODIFIER")]
    pub modifiers: Vec<String>,
}

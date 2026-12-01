# tt

`tt` is a stateless command-line client for Todoist tasks.

## How it works

`tt` talks directly to Todoist’s API and does not maintain a local task
database. For task-listing commands, processing happens in this order:

1. Filters that are not recognized as local criteria are passed straight to
   Todoist and applied by the API. Agenda and inbox views also add their
   built-in Todoist filter at this stage.
2. Local criteria such as `state:`, `tags:`, `date:`, `after:`, `before:`,
   `prio:`, and `project:` are applied to the returned tasks.
3. Agenda shortcuts apply their own date criteria alongside any explicit
   filters. `--days` includes today and any remaining days in the window, plus
   overdue tasks. A window of zero shows only overdue tasks.
4. Results are sorted, limited, and rendered as text or JSON.

Add, modify, complete, and postpone commands send changes to Todoist
immediately; use `--dry-run` where supported to inspect an action without
changing the task. Use `mod project:NAME_OR_ID` to move a task or `mod project:`
to move it to the Inbox. When one command edits fields and moves the task,
field edits are sent first. If the move cannot be confirmed, the command
reports that the field edits succeeded.

## Install

```bash
cargo install --path .
```

Set the token in the environment:

```bash
export TODOIST_API_TOKEN=...
```

Or create `~/.config/tt.toml`:

```toml
[todoist]
token_env = "TODOIST_API_TOKEN"
# token = "..."
# default_filter = "today | overdue"
```

The environment variable takes precedence over the config token. Keep config
files containing tokens private.

## Commands

Task commands are available directly under `tt`:

```bash
tt list
tt list 'today | overdue'
tt list '#Inbox !#Work'
tt agenda
tt agenda today
tt agenda week
tt agenda overdue
tt agenda upcoming --days 14
tt inbox
tt list projects
tt list tags

tt add "Buy milk tomorrow #Inbox @errand p1"
tt add title:"Call Alice" due:tomorrow project:Inbox tag:phone prio:B

tt <remote-id> show
tt <remote-id> done
tt <remote-id> done --dry-run
tt <remote-id> state open
tt <remote-id> postpone
tt <remote-id> postpone --to tomorrow
tt <remote-id> mod title:"New title" sch:tomorrow
tt <remote-id> mod sch:
tt <remote-id> mod dl:
```

Text is the default output. Use global `--output-format json` or
`--output-format ndjson` for scripts. Task IDs are bare remote IDs in structured
output and ID-first actions.

Task tables accept `--columns` and `--line-sep`. Columns are `Id`, `Date`,
`State`, `Type`, `Prio`, `Tags`, `Project`, and `Heading`. A column
list replaces the active set; `+Column` and `-Column` adjust the configured or
built-in defaults:

```bash
tt list --columns Id,Heading
tt list --columns +Project
tt agenda --columns -Project
```

## Rename individual tasks and projects

Find task IDs in the task list. Use JSON to include project IDs.

```bash
tt list --no-default-filter
tt list completed --since 2020-01-01
tt --output-format json list projects
tt --output-format json list projects --archived
tt list --project-id PROJECT_ID
```

`--since` is a UTC date. Use a date before your first completed task to
include all available history. `--until` sets an exclusive UTC end date and
defaults to the current time. Add `--project-id` to limit either task list to
one project.

```bash
tt TASK_ID show
tt project PROJECT_ID show
tt TASK_ID rename "Read the report" --dry-run
tt project PROJECT_ID rename "Research notes" --dry-run
```

A dry run prints the proposed name locally. Omit `--dry-run` to send the
rename to Todoist. Each rename updates one title or project name by ID.
Todoist permissions and edit restrictions apply to completed tasks and
archived projects. Use the completed list to read completed task titles.

## Configuration

`TT_CONFIG` overrides the default `~/.config/tt.toml` location. Configure
Todoist and optional table columns in this file:

```toml
[todoist]
token_env = "TODOIST_API_TOKEN"
default_filter = "today | overdue"

[columns]
tasks = ["Id", "State", "Prio", "Tags", "Project", "Heading"]
agenda = ["Id", "Date", "State", "Type", "Prio", "Tags", "Project", "Heading"]
```

`TT_TODOIST_API_BASE_URL` overrides the API root.

## Logging

`TT_LOG=debug` enables diagnostics. `TT_LOG_HTTP=1` enables scrubbed Todoist
HTTP metadata. `TT_LOG_FORMAT=json` selects JSON logs. HTTP logs include method,
endpoint path, status, pagination counts, and response length. Query values,
cursors, tokens, and request bodies are omitted.

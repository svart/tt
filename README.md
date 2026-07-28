# tt

`tt` is a stateless command-line client for Todoist tasks. It was extracted
from `pkms` so remote task semantics can evolve independently from local
org-mode tasks.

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
tt list 'todoist.filter:today | overdue'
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

`source:todoist` and `src:todoist` remain accepted as no-op compatibility
filters. `source:pkms` and `source:all` are rejected because local tasks stay in
`pkms`.

Text is the default output. Use global `--output-format json` or
`--output-format ndjson` for scripts. Task IDs remain
`todoist:<remote-id>` in structured output. ID-first actions accept either a
bare remote ID or the explicit `todoist:<remote-id>` form.

Task tables accept `--columns` and `--line-sep`. Columns are `Id`, `Date`,
`State`, `Type`, `Prio`, `Tags`, `Project`, `Note`, and `Heading`. A column
list replaces the active set; `+Column` and `-Column` adjust the configured or
built-in defaults:

```bash
tt list --columns Id,Heading
tt list --columns +Project
tt agenda --columns -Project
```

## Configuration migration

`TT_CONFIG` overrides the default `~/.config/tt.toml` location. The Todoist
subtree can be copied directly from the old PKMS config:

```toml
[todoist]
enabled = true # accepted for copy compatibility; tt is always Todoist-enabled
token_env = "TODOIST_API_TOKEN"
default_filter = "today | overdue"

[columns.todoist]
tasks = ["Id", "State", "Prio", "Tags", "Project", "Heading"]
agenda = ["Id", "Date", "State", "Type", "Prio", "Tags", "Project", "Heading"]
```

`TT_TODOIST_API_BASE_URL` overrides the API root. The former
`PKMS_TODOIST_API_BASE_URL` name is accepted during migration.

Todoist descriptions containing `pkms:id:<uuid>` still expose `note_uuid`.
To also resolve `note_title`, set `TT_PKMS_DB_ROOT` (or the existing
`PKMS_DB_ROOT`). `tt` then invokes `pkms resolve` as an optional, loose
integration; the Rust crates remain independent. The executable can be
configured explicitly:

```toml
[pkms]
command = "/path/to/pkms"
db_root = "/path/to/notes"
```

## Logging

`TT_LOG=debug` enables diagnostics. `TT_LOG_HTTP=1` enables scrubbed Todoist
HTTP metadata. `TT_LOG_FORMAT=json` selects JSON logs. HTTP logs include method,
path, status, pagination counts, and response length; they never include the
token, request body, task title, or description. `PKMS_LOG_HTTP` remains an
accepted migration alias.

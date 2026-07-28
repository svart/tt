# Architecture

`tt` is a single-run, stateless Todoist CLI:

1. Parse CLI arguments.
2. Resolve config and the token.
3. Call the Todoist API.
4. Apply local filters, sorting, date windows, and limits.
5. Render text, JSON, or NDJSON and exit.

The source tree is split into three layers:

- `task/` owns source-neutral values used by the Todoist surface: IDs, task
  records, filters, dates, sorting, and modifiers.
- `todoist/client.rs` owns authenticated HTTP, pagination, API DTOs, and safe
  request metadata.
- `todoist/provider.rs` and `todoist/mutation.rs` adapt API reads and writes to
  the task model. `todoist/mod.rs` is CLI orchestration and rendering.

The Todoist API is authoritative. There is no cache, database, daemon, sync
engine, or background process.

The optional PKMS note-title resolver is deliberately a process boundary.
Marker parsing always works locally. If a PKMS database is configured, `tt`
invokes the public `pkms resolve --uuid` command and treats failure as a
non-fatal loss of title enrichment. This avoids a Rust dependency in either
direction.

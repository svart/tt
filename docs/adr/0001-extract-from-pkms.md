# ADR 0001: Extract Todoist tasks from PKMS

Status: accepted

## Context

Org headings and Todoist tasks have different identity, state, recurrence,
project, mutation, and availability semantics. Sharing one provider abstraction
made the local PKMS task model carry remote concerns and made Todoist changes
depend on the PKMS release cycle.

## Decision

`tt` is the sole owner of Todoist HTTP access and Todoist task commands.
`pkms` remains the owner of local org-mode tasks. The old Todoist command
surface is available directly under `tt`, including compatibility
`source:todoist` filters, stable `todoist:<remote-id>` IDs, structured output,
filters, metadata views, Quick Add, structured creation, state changes,
modification, and recurring postponement.

`source:all` is removed instead of recreating cross-process aggregation.
PKMS note markers remain an optional integration through the public `pkms`
executable.

## Consequences

- Todoist behavior can release independently.
- Neither project has a Rust dependency on the other.
- Users migrate the Todoist and Todoist-column config subtrees to `tt.toml`.
- Workflows that combined sources must run `pkms` and `tt` separately and
  combine JSON/NDJSON explicitly if needed.
- The duplicated source-neutral task types in `tt` are now its private
  compatibility model and may diverge as Todoist semantics evolve.

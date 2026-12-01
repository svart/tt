use super::client::TodoistClientConfig;
use super::client::{
    TodoistClient, TodoistCreateTaskRequest, TodoistMetadata, TodoistTask,
    task_to_item_with_metadata,
};
use crate::task::TaskClock;
use crate::task::model::{TaskItem, TaskPriority, TaskProperty};
use crate::task::modifiers::{TaskDateArg, TaskModifierSpec, TaskPriorityArg};
use crate::task::mutation::{
    TaskModChange, TaskModOutput, mod_date, mod_optional_text, mod_title, parse_mutation_due_date,
};
use anyhow::{Context, Result, bail};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct TodoistDoneOutput {
    pub id: String,
    pub remote_id: String,
    pub completed: bool,
    pub dry_run: bool,
}

pub enum TodoistStateOutput {
    Done(TodoistDoneOutput),
    OpenDryRun { id: String },
    Opened(Box<TaskItem>),
}

pub fn set_todoist_state(
    config: &TodoistClientConfig,
    id: &str,
    requested_state: &str,
    dry_run: bool,
) -> Result<TodoistStateOutput> {
    match requested_state.to_ascii_lowercase().as_str() {
        "done" => close_todoist_task(config, id, dry_run).map(TodoistStateOutput::Done),
        "open" => reopen_todoist_task(config, id, dry_run),
        _ => bail!("Todoist state supports only 'open' and 'done'."),
    }
}

pub fn add_todoist_task(config: &TodoistClientConfig, spec: &TaskModifierSpec) -> Result<TaskItem> {
    if is_structured_add(spec) {
        return create_structured_task(config, spec);
    }
    quick_add_task(config, spec)
}

pub fn mod_todoist_task(
    config: &TodoistClientConfig,
    id: &str,
    spec: &TaskModifierSpec,
) -> Result<TaskModOutput> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let existing = client.get_task(id)?;
    let needs_metadata = existing.project_id.is_some() || spec.project.is_some();
    let metadata = if needs_metadata {
        Some(TodoistMetadata::new(client.list_projects()?))
    } else {
        None
    };
    let old_item = task_to_item_with_metadata(existing.clone(), metadata.as_ref());
    let mut request = serde_json::Map::new();
    let mut changes = Vec::new();

    if let Some(title) = mod_title(spec)?.filter(|title| *title != old_item.title) {
        push_change(
            &mut changes,
            TaskProperty::Title,
            Some(old_item.title.clone()),
            Some(title.clone()),
        );
        request.insert("content".to_string(), serde_json::Value::String(title));
    }
    if let Some(description) = spec.description.as_deref().map(str::trim)
        && description != old_item.body.as_deref().unwrap_or_default()
    {
        push_change(
            &mut changes,
            TaskProperty::Description,
            old_item.body.clone(),
            (!description.is_empty()).then(|| description.to_string()),
        );
        request.insert("description".to_string(), serde_json::json!(description));
    }
    if let Some(labels) = &spec.labels
        && *labels != old_item.tags
    {
        let old = (!old_item.tags.is_empty()).then(|| old_item.tags.join(", "));
        let new = (!labels.is_empty()).then(|| labels.join(", "));
        push_change(&mut changes, TaskProperty::Tags, old, new);
        request.insert("labels".to_string(), serde_json::json!(labels));
    }
    if let Some(priority) = spec.priority {
        let priority = match priority {
            TaskPriorityArg::Clear => 1,
            TaskPriorityArg::Set(priority) => priority_value(priority),
        };
        let old = old_item.priority.map(|priority| priority.to_string());
        let new = priority_label(priority);
        if old != new {
            push_change(&mut changes, TaskProperty::Priority, old, new);
            request.insert("priority".to_string(), serde_json::json!(priority));
        }
    }
    for (property, key, previous, requested) in [
        (
            TaskProperty::Scheduled,
            "due_date",
            &old_item.scheduled,
            &spec.due,
        ),
        (
            TaskProperty::Deadline,
            "deadline_date",
            &old_item.deadline,
            &spec.deadline,
        ),
    ] {
        if let Some(date) = mod_date(requested.as_ref()) {
            let old = previous.as_ref().map(|date| date.raw.clone());
            let new = date.as_ref().map(format_task_date);
            if old != new {
                push_change(&mut changes, property, old, new);
                request.insert(key.to_string(), serde_json::json!(date));
            }
        }
    }

    let mut move_to = None;
    if let Some(project) = mod_optional_text(spec.project.as_deref()) {
        let metadata = metadata
            .as_ref()
            .context("Todoist project metadata was not loaded")?;
        let project_id = match project {
            Some(project) => metadata.resolve_project_id(&project)?,
            None => metadata.inbox_project_id()?.to_string(),
        };
        if old_item.project_id.as_deref() != Some(&project_id) {
            let name = metadata.project_name(&project_id).unwrap_or(&project_id);
            push_change(
                &mut changes,
                TaskProperty::Project,
                old_item.project.clone(),
                Some(name.to_string()),
            );
            move_to = Some(project_id);
        }
    }

    if changes.is_empty() {
        return Ok(TaskModOutput {
            changed: false,
            id: id.to_string(),
            changes,
            item: None,
        });
    }

    let mut task = existing;
    let fields_changed = !request.is_empty();
    if fields_changed {
        task = client.update_task(id, &serde_json::Value::Object(request))?;
    }
    if let Some(project_id) = move_to {
        task = client.move_task(id, &project_id).with_context(|| {
            if fields_changed {
                format!("Todoist task {id} fields were updated, but the project move could not be confirmed")
            } else {
                format!("Todoist task {id} project move could not be confirmed")
            }
        })?;
    }
    let item = task_to_item_with_metadata(task, metadata.as_ref());
    Ok(TaskModOutput {
        changed: true,
        id: id.to_string(),
        changes,
        item: Some(item),
    })
}

pub fn postpone_todoist_task(
    config: &TodoistClientConfig,
    id: &str,
    to: Option<&str>,
    clock: TaskClock,
) -> Result<TaskItem> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let existing = client.get_task(id)?;
    let is_recurring = existing
        .due
        .as_ref()
        .and_then(|due| due.is_recurring)
        .unwrap_or(false);
    if !is_recurring {
        bail!("Todoist task {id} is not recurring");
    }
    let update = match to {
        Some(to) => {
            serde_json::json!({ "due_date": parse_mutation_due_date(to, clock.today)? })
        }
        None => {
            let due = existing
                .due
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Todoist task {id} has no due date"))?;
            let due_string = due
                .string
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| {
                    anyhow::anyhow!("Todoist recurring task {id} has no recurrence expression")
                })?;
            let mut update = serde_json::json!({ "due_string": due_string });
            if let Some(lang) = due.lang.as_deref()
                && let Some(update) = update.as_object_mut()
            {
                update.insert("due_lang".to_string(), serde_json::json!(lang));
            }
            update
        }
    };
    let metadata = metadata_for_task(&client, &existing)?;
    let task = client.update_task(id, &update)?;
    let item = task_to_item_with_metadata(task, metadata.as_ref());
    Ok(item)
}

pub fn close_todoist_task(
    config: &TodoistClientConfig,
    id: &str,
    dry_run: bool,
) -> Result<TodoistDoneOutput> {
    if !dry_run {
        let client =
            TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
        client.close_task(id)?;
    }

    Ok(TodoistDoneOutput {
        id: id.to_string(),
        remote_id: id.to_string(),
        completed: !dry_run,
        dry_run,
    })
}

fn reopen_todoist_task(
    config: &TodoistClientConfig,
    id: &str,
    dry_run: bool,
) -> Result<TodoistStateOutput> {
    if dry_run {
        return Ok(TodoistStateOutput::OpenDryRun { id: id.to_string() });
    }
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    client.reopen_task(id)?;
    let task = client.get_task(id)?;
    let metadata = metadata_for_task(&client, &task)?;
    let item = task_to_item_with_metadata(task, metadata.as_ref());
    Ok(TodoistStateOutput::Opened(Box::new(item)))
}

fn is_structured_add(spec: &TaskModifierSpec) -> bool {
    spec.title.is_some()
        || spec.due.is_some()
        || spec.deadline.is_some()
        || !spec.labels().is_empty()
        || spec.priority.is_some()
        || spec.description.is_some()
}

fn create_structured_task(
    config: &TodoistClientConfig,
    spec: &TaskModifierSpec,
) -> Result<TaskItem> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    if spec.title.is_some() && spec.text.is_some() {
        bail!("Structured Todoist task creation uses title: or positional text, not both.");
    }
    let title = spec
        .title
        .as_deref()
        .or(spec.text.as_deref())
        .filter(|title| !title.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("Structured Todoist task creation requires title:"))?;
    let description = spec.description.clone();
    let due_date = add_date("due", spec.due.as_ref())?;
    let deadline_date = add_date("deadline", spec.deadline.as_ref())?;
    let priority = spec.priority.map(add_priority).transpose()?;
    let metadata = TodoistMetadata::new(client.list_projects()?);
    let project_id = spec
        .project
        .as_deref()
        .map(|project| metadata.resolve_project_id(project))
        .transpose()?;
    let request = TodoistCreateTaskRequest {
        content: title.to_string(),
        description,
        project_id,
        labels: spec.labels().to_vec(),
        priority,
        due_date,
        deadline_date,
    };

    let task = client.create_task(&request)?;
    let item = task_to_item_with_metadata(task, Some(&metadata));
    Ok(item)
}

fn quick_add_task(config: &TodoistClientConfig, spec: &TaskModifierSpec) -> Result<TaskItem> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let text = spec
        .text
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("Todoist Quick Add requires task text or title:"))?;
    let text = quick_add_text(text, spec.project.as_deref());
    let response = client.quick_add(&text)?;
    let id = created_task_id(&response)?;
    let task = client.get_task(&id)?;
    let metadata = TodoistMetadata::new(client.list_projects()?);
    let item = task_to_item_with_metadata(task, Some(&metadata));
    Ok(item)
}

fn push_change(
    changes: &mut Vec<TaskModChange>,
    property: TaskProperty,
    old: Option<String>,
    new: Option<String>,
) {
    changes.push(TaskModChange { property, old, new });
}

fn priority_label(priority: u8) -> Option<String> {
    match priority {
        4 => Some("A".to_string()),
        3 => Some("B".to_string()),
        2 => Some("C".to_string()),
        _ => None,
    }
}

fn metadata_for_task(
    client: &TodoistClient,
    task: &TodoistTask,
) -> Result<Option<TodoistMetadata>> {
    if task.project_id.is_some() {
        Ok(Some(TodoistMetadata::new(client.list_projects()?)))
    } else {
        Ok(None)
    }
}

fn created_task_id(response: &serde_json::Value) -> Result<String> {
    response
        .get("id")
        .or_else(|| response.get("task_id"))
        .or_else(|| response.get("task").and_then(|task| task.get("id")))
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!("Todoist create response did not include a task id"))
}

fn add_date(name: &str, value: Option<&TaskDateArg>) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(TaskDateArg::Set(date)) => Ok(Some(date.to_string())),
        Some(TaskDateArg::Clear) => {
            bail!("{name} cannot be cleared when creating a task.")
        }
    }
}

fn add_priority(priority: TaskPriorityArg) -> Result<u8> {
    match priority {
        TaskPriorityArg::Set(priority) => Ok(priority_value(priority)),
        TaskPriorityArg::Clear => {
            bail!("Invalid priority 'none'. Use A, B, or C.")
        }
    }
}

fn priority_value(priority: TaskPriority) -> u8 {
    match priority {
        TaskPriority::A => 4,
        TaskPriority::B => 3,
        TaskPriority::C => 2,
    }
}

fn quick_add_text(text: &str, project: Option<&str>) -> String {
    match project {
        Some(project) if !project.is_empty() => {
            format!("{text} #{}", project.replace(' ', "\\ "))
        }
        _ => text.to_string(),
    }
}

fn format_task_date(date: &crate::task::TaskDateValue) -> String {
    format!("<{date}>")
}

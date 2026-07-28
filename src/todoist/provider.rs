use super::client::{TodoistClient, TodoistMetadata, task_to_item_with_metadata};
use crate::task::{TaskFilters, TaskItem, TaskSourceKind};
use anyhow::Result;
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct TodoistProviderConfig {
    pub token: String,
    pub api_base_url: String,
    pub default_filter: Option<String>,
    pub pkms_command: Option<PathBuf>,
    pub pkms_db_root: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskMetadataRow {
    pub source: TaskSourceKind,
    pub id: String,
    pub name: String,
    pub count: Option<usize>,
}

pub fn list_items(
    config: &TodoistProviderConfig,
    filters: &TaskFilters,
    view_filter: Option<String>,
) -> Result<Vec<TaskItem>> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let requested_filter = filters
        .todoist_filter()
        .map(str::to_string)
        .or(view_filter)
        .or_else(|| config.default_filter.clone());
    let tasks = match requested_filter {
        Some(filter) => client.filter_tasks(&filter)?,
        None => client.list_tasks()?,
    };
    let metadata = if tasks.iter().any(|task| task.project_id.is_some()) {
        Some(TodoistMetadata::new(client.list_projects()?))
    } else {
        None
    };
    let mut items = tasks
        .into_iter()
        .map(|task| task_to_item_with_metadata(task, metadata.as_ref()))
        .collect::<Vec<_>>();
    enrich_items(config, &mut items);
    Ok(items)
}

pub fn get_item(config: &TodoistProviderConfig, id: &str) -> Result<TaskItem> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let task = client.get_task(id)?;
    let metadata = if task.project_id.is_some() {
        Some(TodoistMetadata::new(client.list_projects()?))
    } else {
        None
    };
    let mut item = task_to_item_with_metadata(task, metadata.as_ref());
    enrich_items(config, std::slice::from_mut(&mut item));
    Ok(item)
}

pub fn enrich_items(config: &TodoistProviderConfig, items: &mut [TaskItem]) {
    super::client::enrich_items_with_note_markers(items);
    let Some(command) = config.pkms_command.as_ref() else {
        return;
    };
    for item in items {
        let Some(uuid) = item.note_uuid.as_deref() else {
            continue;
        };
        let mut process = Command::new(command);
        if let Some(db_root) = config.pkms_db_root.as_ref() {
            process.arg("--db").arg(db_root);
        }
        let output = process
            .args([
                "--output-format",
                "json",
                "resolve",
                "--uuid",
                uuid,
                "--limit",
                "1",
            ])
            .output();
        let Ok(output) = output else {
            tracing::debug!("PKMS title resolver could not be started");
            continue;
        };
        if !output.status.success() {
            tracing::debug!("PKMS title resolver returned a failure status");
            continue;
        }
        item.note_title = serde_json::from_slice::<serde_json::Value>(&output.stdout)
            .ok()
            .and_then(|value| {
                value["results"]
                    .as_array()?
                    .first()?
                    .get("title")?
                    .as_str()
                    .map(str::to_string)
            });
    }
}

pub fn project_rows(config: &TodoistProviderConfig) -> Result<Vec<TaskMetadataRow>> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    Ok(client
        .list_projects()?
        .into_iter()
        .map(|project| TaskMetadataRow {
            source: TaskSourceKind::Todoist,
            id: project.id,
            name: project.name,
            count: None,
        })
        .collect())
}

pub fn label_rows(config: &TodoistProviderConfig) -> Result<Vec<TaskMetadataRow>> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    Ok(client
        .list_labels()?
        .into_iter()
        .map(|label| TaskMetadataRow {
            source: TaskSourceKind::Todoist,
            id: label.id,
            name: label.name,
            count: None,
        })
        .collect())
}

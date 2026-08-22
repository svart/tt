use super::client::{TodoistClient, TodoistMetadata, task_to_item_with_metadata};
use crate::task::{TaskFilters, TaskItem};
use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct TodoistProviderConfig {
    pub token: String,
    pub api_base_url: String,
    pub default_filter: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskMetadataRow {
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
    let items = tasks
        .into_iter()
        .map(|task| task_to_item_with_metadata(task, metadata.as_ref()))
        .collect::<Vec<_>>();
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
    let item = task_to_item_with_metadata(task, metadata.as_ref());
    Ok(item)
}

pub fn project_rows(config: &TodoistProviderConfig) -> Result<Vec<TaskMetadataRow>> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    Ok(client
        .list_projects()?
        .into_iter()
        .map(|project| TaskMetadataRow {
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
            id: label.id,
            name: label.name,
            count: None,
        })
        .collect())
}

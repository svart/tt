use crate::task::{
    TaskDate, TaskDateValue, TaskFilters, TaskId, TaskItem, TaskPriority, TaskState, TaskStatus,
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, NaiveDate, NaiveTime, SecondsFormat, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const HTTP_LOG_TARGET: &str = "tt::todoist::http";

pub struct TodoistClient {
    base_url: String,
    token: String,
    agent: ureq::Agent,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TodoistTask {
    pub id: String,
    pub content: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub priority: Option<u8>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub due: Option<TodoistDue>,
    #[serde(default)]
    pub deadline: Option<TodoistDeadline>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TodoistDue {
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub string: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub is_recurring: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TodoistDeadline {
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TodoistProject {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub inbox_project: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TodoistLabel {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct TodoistMetadata {
    projects_by_id: HashMap<String, TodoistProject>,
}

impl TodoistMetadata {
    pub fn new(projects: Vec<TodoistProject>) -> Self {
        let projects_by_id = projects
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect();
        TodoistMetadata { projects_by_id }
    }

    pub fn project_name(&self, id: &str) -> Option<&str> {
        self.projects_by_id
            .get(id)
            .map(|project| project.name.as_str())
    }

    pub fn inbox_project_id(&self) -> Result<&str> {
        self.projects_by_id
            .values()
            .find(|project| project.inbox_project)
            .map(|project| project.id.as_str())
            .context("Todoist Inbox project was not found")
    }

    pub fn resolve_project_id(&self, value: &str) -> Result<String> {
        if self.projects_by_id.contains_key(value) {
            return Ok(value.to_string());
        }

        let matches: Vec<&TodoistProject> = self
            .projects_by_id
            .values()
            .filter(|project| project.name.eq_ignore_ascii_case(value))
            .collect();

        match matches.as_slice() {
            [project] => Ok(project.id.clone()),
            [] => anyhow::bail!("Todoist project '{value}' was not found"),
            _ => anyhow::bail!(
                "Todoist project name '{value}' matches multiple projects; use the project id"
            ),
        }
    }
}

#[derive(Debug, Serialize)]
struct QuickAddRequest<'a> {
    text: &'a str,
    meta: bool,
}

#[derive(Debug, Serialize)]
pub struct TodoistCreateTaskRequest {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Paginated<T> {
    #[serde(alias = "items")]
    results: Vec<T>,
    #[serde(default)]
    next_cursor: Option<String>,
}

impl TodoistClient {
    pub fn with_base_url(base_url: impl Into<String>, token: String) -> Self {
        TodoistClient {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            token,
            agent: todoist_agent(),
        }
    }

    pub fn list_tasks(&self) -> Result<Vec<TodoistTask>> {
        self.get_paginated("/tasks", &[])
    }

    pub fn list_project_items(&self, project_id: &str) -> Result<Vec<TaskItem>> {
        let tasks = self.get_paginated("/tasks", &[("project_id", project_id)])?;
        self.items_with_projects(tasks)
    }

    pub fn list_completed_items(
        &self,
        since: NaiveDate,
        until: Option<NaiveDate>,
        project_id: Option<&str>,
    ) -> Result<Vec<TaskItem>> {
        fn midnight(date: NaiveDate) -> DateTime<Utc> {
            date.and_time(NaiveTime::MIN).and_utc()
        }

        let mut start = midnight(since);
        let end = until.map(midnight).unwrap_or_else(Utc::now);
        ensure!(
            start < end,
            "The completed-task start must be before the exclusive end"
        );

        let mut tasks: Vec<TodoistTask> = Vec::new();
        while start < end {
            // Stay below the API's three-calendar-month limit.
            let next = start + (end - start).min(TimeDelta::days(84));
            let since = start.to_rfc3339_opts(SecondsFormat::AutoSi, true);
            let until = next.to_rfc3339_opts(SecondsFormat::AutoSi, true);
            let mut params = vec![("since", since.as_str()), ("until", until.as_str())];
            if let Some(id) = project_id {
                params.push(("project_id", id));
            }
            tasks.extend(
                self.get_paginated("/tasks/completed/by_completion_date", &params)
                    .with_context(|| {
                        format!("Listing completed tasks from {since} through {until}")
                    })?,
            );
            start = next;
        }

        let mut items = self.items_with_projects(tasks)?;
        for item in &mut items {
            item.status = TaskStatus::Completed;
            item.state = Some(TaskState::new("done"));
        }
        Ok(items)
    }

    pub fn filter_tasks(&self, filter: &str) -> Result<Vec<TodoistTask>> {
        self.get_paginated("/tasks/filter", &[("query", filter)])
    }

    pub fn get_task(&self, id: &str) -> Result<TodoistTask> {
        self.get_json(&format!("/tasks/{id}"))
    }

    pub fn list_projects(&self) -> Result<Vec<TodoistProject>> {
        self.get_paginated("/projects", &[])
    }

    pub fn list_archived_projects(&self) -> Result<Vec<TodoistProject>> {
        self.get_paginated("/projects/archived", &[])
    }

    pub fn get_project(&self, id: &str) -> Result<TodoistProject> {
        self.get_json(&format!("/projects/{id}"))
    }

    pub fn rename_project(&self, id: &str, name: &str) -> Result<TodoistProject> {
        self.post_json(
            &format!("/projects/{id}"),
            &serde_json::json!({ "name": name }),
        )
    }

    pub fn list_labels(&self) -> Result<Vec<TodoistLabel>> {
        self.get_paginated("/labels", &[])
    }

    pub fn quick_add(&self, text: &str) -> Result<serde_json::Value> {
        self.post_json("/tasks/quick", &QuickAddRequest { text, meta: false })
    }

    pub fn create_task(&self, request: &TodoistCreateTaskRequest) -> Result<TodoistTask> {
        self.post_json("/tasks", request)
    }

    pub fn update_task(&self, id: &str, request: &serde_json::Value) -> Result<TodoistTask> {
        self.post_json(&format!("/tasks/{id}"), request)
    }

    pub fn move_task(&self, id: &str, project_id: &str) -> Result<TodoistTask> {
        self.post_json(
            &format!("/tasks/{id}/move"),
            &serde_json::json!({ "project_id": project_id }),
        )
    }

    pub fn close_task(&self, id: &str) -> Result<()> {
        self.post_no_content(&format!("/tasks/{id}/close"), &serde_json::json!({}))
    }

    pub fn reopen_task(&self, id: &str) -> Result<()> {
        self.post_no_content(&format!("/tasks/{id}/reopen"), &serde_json::json!({}))
    }

    fn items_with_projects(&self, tasks: Vec<TodoistTask>) -> Result<Vec<TaskItem>> {
        let metadata = if tasks.iter().any(|task| task.project_id.is_some()) {
            Some(TodoistMetadata::new(self.list_projects()?))
        } else {
            None
        };
        Ok(tasks
            .into_iter()
            .map(|task| task_to_item_with_metadata(task, metadata.as_ref()))
            .collect())
    }

    fn get_paginated<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        params: &[(&str, &str)],
    ) -> Result<Vec<T>> {
        let mut results = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut page_params = params.to_vec();
            page_params.push(("limit", "200"));
            if let Some(ref cursor) = cursor {
                page_params.push(("cursor", cursor.as_str()));
            }
            let page: Paginated<T> = self.get_json(&path_with_query(path, &page_params))?;
            let page_count = page.results.len();
            let total_count = results.len() + page_count;
            let has_next_cursor = page
                .next_cursor
                .as_ref()
                .is_some_and(|next| !next.is_empty());
            tracing::debug!(
                target: HTTP_LOG_TARGET,
                path,
                page_count,
                total_count,
                has_next_cursor,
                "todoist page received"
            );
            results.extend(page.results);
            match page.next_cursor {
                Some(next) if !next.is_empty() => cursor = Some(next),
                _ => break,
            }
        }
        tracing::debug!(
            target: HTTP_LOG_TARGET,
            path,
            total_count = results.len(),
            "todoist pagination completed"
        );
        Ok(results)
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T> {
        log_todoist_request("GET", path);
        let mut response = self
            .agent
            .get(&self.url(path))
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|err| {
                log_todoist_error("GET", path, &err);
                todoist_error(err)
            })?;
        log_todoist_response(
            "GET",
            path,
            response.status().as_u16(),
            response_content_length(&response),
        );
        response
            .body_mut()
            .read_json()
            .context("Failed to parse Todoist response")
    }

    fn post_json<T: for<'de> Deserialize<'de>, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        log_todoist_request("POST", path);
        let mut response = self
            .agent
            .post(&self.url(path))
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(body)
            .map_err(|err| {
                log_todoist_error("POST", path, &err);
                todoist_error(err)
            })?;
        log_todoist_response(
            "POST",
            path,
            response.status().as_u16(),
            response_content_length(&response),
        );
        response
            .body_mut()
            .read_json()
            .context("Failed to parse Todoist response")
    }

    fn post_no_content<B: Serialize>(&self, path: &str, body: &B) -> Result<()> {
        log_todoist_request("POST", path);
        let response = self
            .agent
            .post(&self.url(path))
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(body)
            .map_err(|err| {
                log_todoist_error("POST", path, &err);
                todoist_error(err)
            })?;
        log_todoist_response(
            "POST",
            path,
            response.status().as_u16(),
            response_content_length(&response),
        );
        Ok(())
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }
}

#[derive(Debug, Clone)]
pub struct TodoistClientConfig {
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
    config: &TodoistClientConfig,
    filters: &TaskFilters,
    view_filter: Option<String>,
) -> Result<Vec<TaskItem>> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let requested_filter = match (view_filter, filters.todoist_query()) {
        (Some(view), Some(query)) => Some(format!("({view}) & ({query})")),
        (Some(view), None) => Some(view),
        (None, Some(query)) => Some(query),
        (None, None) => config.default_filter.clone(),
    };
    let tasks = match requested_filter {
        Some(filter) => client.filter_tasks(&filter)?,
        None => client.list_tasks()?,
    };
    client.items_with_projects(tasks)
}

pub fn get_item(config: &TodoistClientConfig, id: &str) -> Result<TaskItem> {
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

pub fn project_rows(config: &TodoistClientConfig, archived: bool) -> Result<Vec<TaskMetadataRow>> {
    let client = TodoistClient::with_base_url(config.api_base_url.clone(), config.token.clone());
    let projects = if archived {
        client.list_archived_projects()?
    } else {
        client.list_projects()?
    };
    Ok(projects
        .into_iter()
        .map(|project| TaskMetadataRow {
            id: project.id,
            name: project.name,
            count: None,
        })
        .collect())
}

pub fn label_rows(config: &TodoistClientConfig) -> Result<Vec<TaskMetadataRow>> {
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

fn todoist_agent() -> ureq::Agent {
    let tls_config = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls_config)
        .build()
        .new_agent()
}

pub fn task_to_item_with_metadata(
    task: TodoistTask,
    metadata: Option<&TodoistMetadata>,
) -> TaskItem {
    let id = task
        .id
        .parse::<TaskId>()
        .expect("Todoist returned an invalid task ID");
    let display_id = id.display_id();
    let project_id = task.project_id;
    let project = project_id.as_ref().map(|id| {
        metadata
            .and_then(|metadata| metadata.project_name(id))
            .unwrap_or(id)
            .to_string()
    });
    TaskItem {
        id,
        display_id,
        title: task.content,
        body: non_empty(task.description),
        status: TaskStatus::Open,
        state: Some(TaskState::new("open")),
        priority: task.priority.and_then(todoist_priority),
        scheduled: task
            .due
            .map(|due| normalized_task_date(due.date, due.string)),
        deadline: task
            .deadline
            .map(|deadline| normalized_task_date(deadline.date, None)),
        tags: task.labels,
        project,
        project_id,
        url: task.url,
        is_overdue: false,
    }
}

fn todoist_priority(priority: u8) -> Option<TaskPriority> {
    match priority {
        4 => Some(TaskPriority::A),
        3 => Some(TaskPriority::B),
        2 => Some(TaskPriority::C),
        _ => None,
    }
}

fn non_empty(value: String) -> Option<String> {
    if value.is_empty() { None } else { Some(value) }
}

fn normalized_task_date(date: Option<String>, fallback_raw: Option<String>) -> TaskDate {
    let normalized = date.as_deref().map(normalize_todoist_date);
    let raw = normalized
        .as_deref()
        .map(|date| format!("<{date}>"))
        .or(fallback_raw)
        .unwrap_or_default();
    let date = date
        .as_deref()
        .map(|date| TaskDateValue::new(date.split('T').next().unwrap_or(date)));
    TaskDate { raw, date }
}

fn normalize_todoist_date(date: &str) -> String {
    let Some((day, time)) = date.split_once('T') else {
        return date.to_string();
    };
    let hour_minute = time.get(..5).unwrap_or(time);
    format!("{day} {hour_minute}")
}

fn path_with_query(path: &str, params: &[(&str, &str)]) -> String {
    if params.is_empty() {
        return path.to_string();
    }
    let query = params
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{path}?{query}")
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn todoist_error(err: ureq::Error) -> anyhow::Error {
    match err {
        ureq::Error::StatusCode(code) => anyhow::anyhow!("Todoist API returned HTTP {code}"),
        other => anyhow::anyhow!("Todoist API request failed: {other}"),
    }
}

fn endpoint_path(path: &str) -> &str {
    path.split_once('?').map_or(path, |(endpoint, _)| endpoint)
}

fn log_todoist_request(method: &'static str, path: &str) {
    tracing::debug!(
        target: HTTP_LOG_TARGET,
        method,
        path = endpoint_path(path),
        "todoist request"
    );
}

fn log_todoist_response(
    method: &'static str,
    path: &str,
    status: u16,
    content_length: Option<u64>,
) {
    tracing::debug!(
        target: HTTP_LOG_TARGET,
        method,
        path = endpoint_path(path),
        status,
        content_length,
        "todoist response"
    );
}

fn log_todoist_error(method: &'static str, path: &str, err: &ureq::Error) {
    tracing::debug!(
        target: HTTP_LOG_TARGET,
        method,
        path = endpoint_path(path),
        status = match err { ureq::Error::StatusCode(code) => Some(*code), _ => None },
        "todoist request failed"
    );
}

fn response_content_length(response: &ureq::http::Response<ureq::Body>) -> Option<u64> {
    response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_filter_query_url() {
        assert_eq!(
            path_with_query(
                "/tasks/filter",
                &[("query", "today | overdue"), ("limit", "200")]
            ),
            "/tasks/filter?query=today%20%7C%20overdue&limit=200"
        );
    }
}

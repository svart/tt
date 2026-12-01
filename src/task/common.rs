use anyhow::{Result, bail};
use chrono::NaiveDate;

use super::model::TaskItem;

pub const TASK_SORT_FIELD_HELP: &str =
    "priority, date, scheduled, deadline, state, task, title, or project";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskSortField {
    Priority,
    Date,
    Scheduled,
    Deadline,
    State,
    Task,
    Title,
    Project,
}

impl TaskSortField {
    pub fn parse(field: &str) -> Result<Self> {
        match field {
            "priority" => Ok(TaskSortField::Priority),
            "date" => Ok(TaskSortField::Date),
            "scheduled" => Ok(TaskSortField::Scheduled),
            "deadline" => Ok(TaskSortField::Deadline),
            "state" => Ok(TaskSortField::State),
            "task" => Ok(TaskSortField::Task),
            "title" => Ok(TaskSortField::Title),
            "project" => Ok(TaskSortField::Project),
            other => bail!("Unknown task sort field '{other}'. Use {TASK_SORT_FIELD_HELP}."),
        }
    }
}

pub fn apply_limit<T>(items: &mut Vec<T>, limit: Option<usize>) -> usize {
    let total = items.len();
    if let Some(limit) = limit {
        items.truncate(limit);
    }
    total
}

pub fn agenda_window_cutoff(today: NaiveDate, days: i64) -> Result<NaiveDate> {
    if days < 0 {
        bail!("--days must be nonnegative");
    }
    chrono::Duration::try_days(days - 1)
        .and_then(|duration| today.checked_add_signed(duration))
        .ok_or_else(|| anyhow::anyhow!("--days exceeds the supported date range"))
}

pub fn agenda_day_section_label(today: NaiveDate, date: NaiveDate) -> String {
    match (date - today).num_days() {
        0 => "Today".to_string(),
        1 => "Tomorrow".to_string(),
        _ => date.format("%Y-%m-%d %a").to_string(),
    }
}

pub fn parse_task_sort_fields(sort: &str) -> Result<Vec<TaskSortField>> {
    let fields: Vec<&str> = sort
        .split(',')
        .map(|field| field.trim())
        .filter(|field| !field.is_empty())
        .collect();
    if fields.is_empty() {
        bail!("Task sort must include at least one field");
    }
    fields.into_iter().map(TaskSortField::parse).collect()
}

pub fn sort_task_items(items: &mut [TaskItem], fields: &[TaskSortField]) {
    items.sort_by(|a, b| {
        for &field in fields {
            let ord = match field {
                TaskSortField::Priority => a.priority_sort_value().cmp(&b.priority_sort_value()),
                TaskSortField::Date => a.effective_date().cmp(&b.effective_date()),
                TaskSortField::Scheduled => a.scheduled_date_str().cmp(&b.scheduled_date_str()),
                TaskSortField::Deadline => a.deadline_date_str().cmp(&b.deadline_date_str()),
                TaskSortField::State => a.state.cmp(&b.state),
                TaskSortField::Task | TaskSortField::Title => a.title.cmp(&b.title),
                TaskSortField::Project => a.project.cmp(&b.project),
            };
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        a.display_id
            .cmp(&b.display_id)
            .then_with(|| a.title.cmp(&b.title))
    });
}

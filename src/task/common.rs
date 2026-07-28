use anyhow::{Result, bail};
use chrono::NaiveDate;

use super::model::TaskItem;

pub const TASK_SORT_FIELD_HELP: &str =
    "priority, date, scheduled, deadline, file, source, state, task, title, or project";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskSortField {
    Priority,
    Date,
    Scheduled,
    Deadline,
    File,
    Source,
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
            "file" => Ok(TaskSortField::File),
            "source" => Ok(TaskSortField::Source),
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

pub fn agenda_window_cutoff(today: NaiveDate, days: i64) -> Option<NaiveDate> {
    if days <= 0 {
        return None;
    }
    chrono::Duration::try_days(days - 1).and_then(|duration| today.checked_add_signed(duration))
}

pub fn date_in_agenda_window(date: NaiveDate, today: NaiveDate, days: i64) -> bool {
    agenda_window_cutoff(today, days).is_some_and(|cutoff| date >= today && date <= cutoff)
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

pub fn retain_agenda_window_task_items_on(items: &mut Vec<TaskItem>, days: i64, today: NaiveDate) {
    items.retain(|item| {
        item.is_overdue_on(today)
            || item
                .dates()
                .into_iter()
                .any(|date| date_in_agenda_window(date, today, days))
    });
}

pub fn sort_task_items(items: &mut [TaskItem], fields: &[TaskSortField]) {
    items.sort_by(|a, b| {
        for &field in fields {
            let ord = match field {
                TaskSortField::Priority => a.priority_sort_value().cmp(&b.priority_sort_value()),
                TaskSortField::Date => a.effective_date().cmp(&b.effective_date()),
                TaskSortField::Scheduled => a.scheduled_date_str().cmp(&b.scheduled_date_str()),
                TaskSortField::Deadline => a.deadline_date_str().cmp(&b.deadline_date_str()),
                TaskSortField::File => a.note_title.cmp(&b.note_title),
                TaskSortField::Source => a.source.as_str().cmp(b.source.as_str()),
                TaskSortField::State => a.state.cmp(&b.state),
                TaskSortField::Task | TaskSortField::Title => a.title.cmp(&b.title),
                TaskSortField::Project => a.project.cmp(&b.project),
            };
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        a.source
            .as_str()
            .cmp(b.source.as_str())
            .then_with(|| a.source_id.cmp(&b.source_id))
            .then_with(|| a.title.cmp(&b.title))
    });
}

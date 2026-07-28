use super::model::{TaskDateValue, TaskItem, TaskProperty};
use super::modifiers::{TaskDateArg, TaskModifierSpec, parse_task_date_arg_on};
use anyhow::{Result, bail};
use chrono::NaiveDate;
use serde::Serialize;

pub fn validate_mod_source(spec: &TaskModifierSpec) -> Result<()> {
    if let Some(source) = spec.source
        && source.as_str() != "todoist"
    {
        bail!("Task source cannot be changed by task mod.");
    }
    Ok(())
}

pub fn mod_title(spec: &TaskModifierSpec) -> Result<Option<String>> {
    Ok(spec
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_string))
}

pub fn mod_optional_text(value: Option<&str>) -> Option<Option<String>> {
    value.map(|value| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

pub fn mod_date(value: Option<&TaskDateArg>) -> Option<Option<TaskDateValue>> {
    value.map(|date| date.as_value().cloned())
}

pub fn parse_mutation_due_date(value: &str, today: NaiveDate) -> Result<String> {
    Ok(parse_task_date_arg_on("due", value, today)?.to_string())
}

#[derive(Debug, Serialize)]
pub struct TaskModChange {
    pub property: TaskProperty,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TaskModOutput {
    pub changed: bool,
    pub id: String,
    pub changes: Vec<TaskModChange>,
    pub item: Option<TaskItem>,
}

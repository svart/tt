use anyhow::{Result, bail};
use serde::Serialize;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct TaskId(String);

impl TaskId {
    pub fn display_id(&self) -> String {
        self.0.clone()
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for TaskId {
    type Err = anyhow::Error;

    fn from_str(input: &str) -> Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            bail!("Todoist task ID cannot be empty");
        }
        if trimmed.chars().any(char::is_whitespace) {
            bail!("Todoist task ID cannot contain whitespace");
        }
        if trimmed.contains(':') {
            bail!("Todoist task IDs must be bare remote IDs");
        }
        if let Some(legacy_id) = trimmed.strip_prefix('p')
            && !legacy_id.is_empty()
            && legacy_id
                .chars()
                .all(|character| character.is_ascii_digit())
        {
            bail!("Todoist task IDs must be bare remote IDs");
        }
        Ok(Self(trimmed.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_remote_id() {
        let id = "12".parse::<TaskId>().unwrap();
        assert_eq!(id.display_id(), "12");
        assert_eq!(id.to_string(), "12");
    }

    #[test]
    fn rejects_todoist_prefixed_id() {
        assert!("todoist:123456789".parse::<TaskId>().is_err());
    }

    #[test]
    fn formats_todoist_id_as_bare_remote_id() {
        let id = "123456789".parse::<TaskId>().unwrap();
        assert_eq!(id.display_id(), "123456789");
        assert_eq!(id.to_string(), "123456789");
    }

    #[test]
    fn rejects_non_bare_remote_ids() {
        for value in ["p12", "linear:ABC-123"] {
            assert!(value.parse::<TaskId>().is_err(), "{value}");
        }
    }

    #[test]
    fn rejects_invalid_ids() {
        assert!("".parse::<TaskId>().is_err());
        assert!("t 4".parse::<TaskId>().is_err());
    }
}

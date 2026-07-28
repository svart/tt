use chrono::{Local, NaiveDate};

#[derive(Debug, Clone, Copy)]
pub struct TaskClock {
    pub today: NaiveDate,
}

impl TaskClock {
    pub fn now() -> Self {
        let now = Local::now();
        Self {
            today: now.date_naive(),
        }
    }
}

use crate::cli::OutputFormat;
use anyhow::Result;
use serde::Serialize;

pub struct OutputContext {
    format: OutputFormat,
}

impl OutputContext {
    pub fn new(format: OutputFormat) -> Self {
        Self { format }
    }

    pub fn format(&self) -> OutputFormat {
        self.format
    }

    pub fn is_text(&self) -> bool {
        self.format == OutputFormat::Text
    }

    pub fn print_one<T: Serialize>(&self, value: &T) -> Result<()> {
        match self.format {
            OutputFormat::Text => unreachable!("text output must be rendered by the command"),
            OutputFormat::Json => println!("{}", serde_json::to_string_pretty(value)?),
            OutputFormat::Ndjson => println!("{}", serde_json::to_string(value)?),
        }
        Ok(())
    }

    pub fn print_list<T: Serialize>(&self, values: &[T]) -> Result<()> {
        match self.format {
            OutputFormat::Text => unreachable!("text output must be rendered by the command"),
            OutputFormat::Json => println!("{}", serde_json::to_string_pretty(values)?),
            OutputFormat::Ndjson => {
                for value in values {
                    println!("{}", serde_json::to_string(value)?);
                }
            }
        }
        Ok(())
    }
}

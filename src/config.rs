use crate::output::OutputContext;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    todoist: Option<TodoistConfig>,
    columns: Option<ColumnsConfig>,
    pkms: Option<PkmsConfig>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TodoistConfig {
    #[serde(default)]
    enabled: bool,
    token: Option<String>,
    token_env: Option<String>,
    default_filter: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PkmsConfig {
    command: Option<PathBuf>,
    db_root: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnDefaults {
    tasks: Option<Vec<String>>,
    agenda: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ColumnsConfig {
    Global(Vec<String>),
    Matrix { todoist: Option<ColumnDefaults> },
}

#[derive(Debug, Clone)]
pub struct ResolvedConfig {
    token: Option<String>,
    pub api_base_url: String,
    pub default_filter: Option<String>,
    task_columns: Option<Vec<String>>,
    agenda_columns: Option<Vec<String>>,
    pub pkms_command: Option<PathBuf>,
    pub pkms_db_root: Option<PathBuf>,
    pub config_path: PathBuf,
}

impl ResolvedConfig {
    pub fn load() -> Result<Self> {
        let config_path = std::env::var_os("TT_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::config_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("tt.toml")
            });
        let file = if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .with_context(|| format!("Failed to read {}", config_path.display()))?;
            toml::from_str::<FileConfig>(&raw)
                .with_context(|| format!("Failed to parse {}", config_path.display()))?
        } else {
            FileConfig::default()
        };
        let todoist = file.todoist.unwrap_or_default();
        let token_env = todoist.token_env.as_deref().unwrap_or("TODOIST_API_TOKEN");
        let token = std::env::var(token_env)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| todoist.token.filter(|value| !value.trim().is_empty()));
        let api_base_url = std::env::var("TT_TODOIST_API_BASE_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| std::env::var("PKMS_TODOIST_API_BASE_URL").ok())
            .unwrap_or_else(|| "https://api.todoist.com/api/v1".to_string());
        let (task_columns, agenda_columns) = match file.columns {
            Some(ColumnsConfig::Global(columns)) => (Some(columns.clone()), Some(columns)),
            Some(ColumnsConfig::Matrix { todoist }) => todoist
                .map(|columns| (columns.tasks, columns.agenda))
                .unwrap_or_default(),
            None => (None, None),
        };
        let _ = todoist.enabled; // accepted so an existing PKMS Todoist section can be copied.
        let pkms = file.pkms.unwrap_or_default();
        let pkms_db_root = std::env::var_os("TT_PKMS_DB_ROOT")
            .or_else(|| std::env::var_os("PKMS_DB_ROOT"))
            .map(PathBuf::from)
            .or(pkms.db_root);
        let pkms_command = pkms_db_root
            .as_ref()
            .map(|_| pkms.command.unwrap_or_else(|| PathBuf::from("pkms")));
        Ok(Self {
            token,
            api_base_url,
            default_filter: todoist.default_filter,
            task_columns,
            agenda_columns,
            pkms_command,
            pkms_db_root,
            config_path,
        })
    }

    pub fn token(&self) -> Result<String> {
        self.token.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "Todoist token is not configured. Set TODOIST_API_TOKEN or [todoist].token in {}",
                self.config_path.display()
            )
        })
    }

    pub fn columns(&self, agenda: bool) -> Option<&[String]> {
        if agenda {
            self.agenda_columns.as_deref()
        } else {
            self.task_columns.as_deref()
        }
    }
}

#[derive(Serialize)]
struct InfoOutput<'a> {
    config_path: String,
    token_configured: bool,
    api_base_url: &'a str,
    default_filter: Option<&'a str>,
}

pub fn print_info(config: &ResolvedConfig, output: &OutputContext) -> Result<()> {
    let info = InfoOutput {
        config_path: config.config_path.display().to_string(),
        token_configured: config.token.is_some(),
        api_base_url: &config.api_base_url,
        default_filter: config.default_filter.as_deref(),
    };
    if output.is_text() {
        println!("tt configuration");
        println!("  config file: {}", info.config_path);
        println!(
            "  token:       {}",
            if info.token_configured {
                "configured"
            } else {
                "not configured"
            }
        );
        println!("  api base:    {}", info.api_base_url);
        if let Some(filter) = info.default_filter {
            println!("  filter:      {filter}");
        }
        Ok(())
    } else {
        output.print_one(&info)
    }
}

pub fn require_todoist_source(value: &str) -> Result<()> {
    match value.to_ascii_lowercase().as_str() {
        "todoist" => Ok(()),
        "pkms" | "all" => bail!(
            "tt manages Todoist tasks only; source:{value} is not available. Use pkms for local tasks."
        ),
        _ => bail!("Unknown task source '{value}'. Use source:todoist."),
    }
}

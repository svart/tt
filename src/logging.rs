use tracing_subscriber::EnvFilter;

const HTTP_DIRECTIVE: &str = "tt::todoist::http=debug";

pub fn init() {
    let log = std::env::var("TT_LOG").ok();
    let http = std::env::var("TT_LOG_HTTP")
        .ok()
        .or_else(|| std::env::var("PKMS_LOG_HTTP").ok());
    let Some(filter) = log_filter(log.as_deref(), http.as_deref()) else {
        return;
    };
    let json = std::env::var("TT_LOG_FORMAT")
        .ok()
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("json"));
    if json {
        let _ = tracing_subscriber::fmt()
            .json()
            .with_ansi(false)
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .try_init();
    }
}

fn log_filter(log: Option<&str>, http: Option<&str>) -> Option<EnvFilter> {
    let mut directives = Vec::new();
    if let Some(value) = log.map(str::trim)
        && !disabled(value)
    {
        directives.push(if value == "1" || value.eq_ignore_ascii_case("true") {
            "debug".to_string()
        } else {
            value.to_string()
        });
    }
    if http.is_some_and(|value| !disabled(value.trim())) {
        directives.push(HTTP_DIRECTIVE.to_string());
    }
    (!directives.is_empty())
        .then(|| EnvFilter::try_new(directives.join(",")).ok())
        .flatten()
}

fn disabled(value: &str) -> bool {
    value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_logging_has_a_narrow_target() {
        assert_eq!(
            log_filter(None, Some("1")).unwrap().to_string(),
            HTTP_DIRECTIVE
        );
    }
}

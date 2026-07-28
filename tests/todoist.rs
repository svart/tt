mod support;

use serde_json::{Value, json};
use support::{
    mock, mock_bodies, mock_with_token, run, run_with_config, run_with_config_token, run_with_env,
};

fn assert_success(output: &std::process::Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn list_preserves_pagination_metadata_and_stable_ids() {
    let (base, server) = mock(vec![
        (
            "GET",
            "/tasks?limit=200",
            r#"{"results":[{"id":"abc","content":"Buy milk","description":"","project_id":"inbox","priority":4,"labels":["errand"],"due":{"date":"2026-05-23","string":"today"}}],"next_cursor":"next"}"#,
        ),
        (
            "GET",
            "/tasks?limit=200&cursor=next",
            r#"{"results":[{"id":"def","content":"Call Sam","priority":1,"labels":[]}],"next_cursor":null}"#,
        ),
        (
            "GET",
            "/projects?limit=200",
            r#"{"results":[{"id":"inbox","name":"Inbox"}],"next_cursor":null}"#,
        ),
    ]);
    let output = run(&["--output-format", "json", "task", "list"], &base);
    server.join().unwrap();
    assert_success(&output);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["items"].as_array().unwrap().len(), 2);
    let item = value["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["source_id"] == "abc")
        .unwrap();
    assert_eq!(item["display_id"], "todoist:abc");
    assert_eq!(item["project"], "Inbox");
    assert_eq!(item["priority"], "A");
}

#[test]
fn source_todoist_is_compatible_and_source_all_is_rejected() {
    let (base, server) = mock(vec![(
        "GET",
        "/tasks?limit=200",
        r#"{"results":[],"next_cursor":null}"#,
    )]);
    let output = run(
        &["--output-format", "json", "task", "list", "source:todoist"],
        &base,
    );
    server.join().unwrap();
    assert_success(&output);

    let output = run(
        &["--output-format", "json", "task", "list", "source:all"],
        "http://127.0.0.1:1",
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not available"));
}

#[test]
fn explicit_filter_is_forwarded_to_todoist() {
    let (base, server) = mock(vec![(
        "GET",
        "/tasks/filter?query=today%20%7C%20overdue&limit=200",
        r#"{"results":[{"id":"abc","content":"Filtered","priority":1}],"next_cursor":null}"#,
    )]);
    let output = run(
        &[
            "--output-format",
            "json",
            "task",
            "list",
            "todoist.filter:today | overdue",
        ],
        &base,
    );
    server.join().unwrap();
    assert_success(&output);
}

#[test]
fn agenda_and_inbox_use_server_side_filters() {
    let (base, server) = mock(vec![
        (
            "GET",
            "/tasks/filter?query=%21no%20date&limit=200",
            r#"{"results":[],"next_cursor":null}"#,
        ),
        (
            "GET",
            "/tasks/filter?query=%23Inbox&limit=200",
            r#"{"results":[],"next_cursor":null}"#,
        ),
    ]);
    let today = run(
        &["--output-format", "json", "task", "agenda", "today"],
        &base,
    );
    assert_success(&today);
    let inbox = run(&["--output-format", "json", "task", "inbox"], &base);
    server.join().unwrap();
    assert_success(&inbox);
}

#[test]
fn text_agenda_keeps_overdue_and_upcoming_sections() {
    let (base, server) = mock(vec![(
        "GET",
        "/tasks/filter?query=%21no%20date&limit=200",
        r#"{"results":[{"id":"old","content":"Late","priority":1,"due":{"date":"2020-01-01"}},{"id":"future","content":"Later","priority":1,"due":{"date":"2099-01-01"}}],"next_cursor":null}"#,
    )]);
    let output = run(&["task", "agenda"], &base);
    server.join().unwrap();
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("╭─── Overdue"));
    assert!(stdout.contains("╭─── Upcoming"));
    assert!(stdout.contains("Late"));
    assert!(stdout.contains("Later"));
}

#[test]
fn text_agenda_uses_pkms_sectioned_table_rendering() {
    let (base, server) = mock(vec![(
        "GET",
        "/tasks/filter?query=%21no%20date&limit=200",
        r#"{"results":[{"id":"old","content":"Late","priority":1,"due":{"date":"2020-01-01"}},{"id":"future","content":"Later","priority":1,"due":{"date":"2099-01-01"}}],"next_cursor":null}"#,
    )]);
    let output = run(&["task", "agenda"], &base);
    server.join().unwrap();
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(stdout.matches(" Id ").count(), 1, "stdout:\n{stdout}");
    assert!(stdout.contains("╭─── Overdue "), "stdout:\n{stdout}");
    assert!(stdout.contains("╭─── Upcoming "), "stdout:\n{stdout}");
    assert!(!stdout.contains('┬'), "stdout:\n{stdout}");
    assert!(!stdout.contains('│'), "stdout:\n{stdout}");
}

#[test]
fn table_columns_use_config_and_cli_adjustments() {
    let config = r#"
[todoist]
token_env = "TODOIST_API_TOKEN"

[columns.todoist]
tasks = ["Id", "Heading"]
"#;
    let (base, server) = mock(vec![
        (
            "GET",
            "/tasks?limit=200",
            r#"{"results":[{"id":"abc","content":"Configured","project_id":"work","priority":1}],"next_cursor":null}"#,
        ),
        (
            "GET",
            "/projects?limit=200",
            r#"{"results":[{"id":"work","name":"Work"}],"next_cursor":null}"#,
        ),
    ]);
    let output = run_with_config(
        &["task", "list", "--columns", "+Project"],
        &base,
        config,
        &[("TODOIST_API_TOKEN", "test-token")],
    );
    server.join().unwrap();
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(" Id "));
    assert!(stdout.contains(" Heading "));
    assert!(stdout.contains(" Project "));
    assert!(!stdout.contains(" State "));
}

#[test]
fn explicit_table_columns_override_invalid_config() {
    let config = r#"
[todoist]
token_env = "TODOIST_API_TOKEN"

[columns.todoist]
tasks = ["Unknown"]
"#;
    let (base, server) = mock(vec![(
        "GET",
        "/tasks?limit=200",
        r#"{"results":[{"id":"abc","content":"Override","priority":1}],"next_cursor":null}"#,
    )]);
    let output = run_with_config(
        &["task", "list", "--columns", "Id,Heading"],
        &base,
        config,
        &[("TODOIST_API_TOKEN", "test-token")],
    );
    server.join().unwrap();
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(" Id "));
    assert!(stdout.contains(" Heading "));
}

#[test]
fn http_logging_excludes_tokens_and_task_content() {
    let (base, server) = mock(vec![(
        "GET",
        "/tasks?limit=200",
        r#"{"results":[{"id":"abc","content":"private task text","priority":1}],"next_cursor":null}"#,
    )]);
    let output = run_with_env(
        &["--output-format", "json", "task", "list"],
        &base,
        &[("TT_LOG_HTTP", "1")],
    );
    server.join().unwrap();
    assert_success(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("method=\"GET\""));
    assert!(stderr.contains("path=\"/tasks?limit=200\""));
    assert!(!stderr.contains("test-token"));
    assert!(!stderr.contains("private task text"));
}

#[test]
fn marker_and_show_keep_pkms_note_uuid_without_pkms_dependency() {
    let (base, server) = mock(vec![(
        "GET",
        "/tasks/abc",
        r#"{"id":"abc","content":"Linked","description":"context pkms:id:11111111-2222-4333-8444-555555555555","priority":1}"#,
    )]);
    let output = run(
        &["--output-format", "json", "task", "todoist:abc", "show"],
        &base,
    );
    server.join().unwrap();
    assert_success(&output);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["note_uuid"], "11111111-2222-4333-8444-555555555555");
}

#[test]
fn config_token_is_supported_without_exposing_it() {
    let (base, server) = mock_with_token(
        vec![(
            "GET",
            "/tasks?limit=200",
            r#"{"results":[],"next_cursor":null}"#,
        )],
        "config-token",
    );
    let output = run_with_config_token(&["--output-format", "json", "task", "list"], &base);
    server.join().unwrap();
    assert_success(&output);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("config-token"));
}

#[test]
fn quick_add_preserves_request_and_created_item_contract() {
    let (base, server) = mock_bodies(vec![
        (
            "POST",
            "/tasks/quick",
            json!({"text":"Buy milk #Work","meta":false}),
            r#"{"id":"abc"}"#,
        ),
        (
            "GET",
            "/tasks/abc",
            Value::Null,
            r#"{"id":"abc","content":"Buy milk","project_id":"work","priority":1}"#,
        ),
        (
            "GET",
            "/projects?limit=200",
            Value::Null,
            r#"{"results":[{"id":"work","name":"Work"}],"next_cursor":null}"#,
        ),
    ]);
    let output = run(
        &[
            "--output-format",
            "json",
            "task",
            "add",
            "Buy milk",
            "project:Work",
        ],
        &base,
    );
    server.join().unwrap();
    assert_success(&output);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["created"], true);
    assert_eq!(value["item"]["display_id"], "todoist:abc");
}

#[test]
fn structured_add_preserves_field_request() {
    let (base, server) = mock_bodies(vec![
        (
            "GET",
            "/projects?limit=200",
            Value::Null,
            r#"{"results":[{"id":"work","name":"Work"}],"next_cursor":null}"#,
        ),
        (
            "POST",
            "/tasks",
            json!({
                "content":"Ship release",
                "description":"carefully",
                "project_id":"work",
                "labels":["ops"],
                "priority":4,
                "due_date":"2026-08-01"
            }),
            r#"{"id":"new","content":"Ship release","description":"carefully","project_id":"work","labels":["ops"],"priority":4,"due":{"date":"2026-08-01"}}"#,
        ),
    ]);
    let output = run(
        &[
            "--output-format",
            "json",
            "task",
            "add",
            "title:Ship release",
            "desc:carefully",
            "project:Work",
            "tags:ops",
            "prio:A",
            "due:2026-08-01",
        ],
        &base,
    );
    server.join().unwrap();
    assert_success(&output);
}

#[test]
fn close_reopen_and_dry_run_preserve_semantics() {
    let (base, server) = mock(vec![
        ("POST", "/tasks/abc/close", ""),
        ("POST", "/tasks/abc/reopen", ""),
        (
            "GET",
            "/tasks/abc",
            r#"{"id":"abc","content":"Again","priority":1}"#,
        ),
    ]);
    let closed = run(
        &["--output-format", "json", "task", "todoist:abc", "done"],
        &base,
    );
    assert_success(&closed);
    let reopened = run(
        &[
            "--output-format",
            "json",
            "task",
            "todoist:abc",
            "state",
            "open",
        ],
        &base,
    );
    server.join().unwrap();
    assert_success(&reopened);

    let dry = run(
        &[
            "--output-format",
            "json",
            "task",
            "todoist:abc",
            "done",
            "--dry-run",
        ],
        "http://127.0.0.1:1",
    );
    assert_success(&dry);
    let value: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(value["dry_run"], true);
}

#[test]
fn modify_and_postpone_preserve_update_bodies() {
    let (base, server) = mock_bodies(vec![
        (
            "GET",
            "/tasks/abc",
            Value::Null,
            r#"{"id":"abc","content":"Old","priority":1,"due":{"date":"2026-07-28","string":"every day","lang":"en","is_recurring":true}}"#,
        ),
        (
            "POST",
            "/tasks/abc",
            json!({"content":"New","priority":4}),
            "",
        ),
        (
            "GET",
            "/tasks/abc",
            Value::Null,
            r#"{"id":"abc","content":"New","priority":4,"due":{"date":"2026-07-28","string":"every day","lang":"en","is_recurring":true}}"#,
        ),
        (
            "GET",
            "/tasks/abc",
            Value::Null,
            r#"{"id":"abc","content":"New","priority":4,"due":{"date":"2026-07-28","string":"every day","lang":"en","is_recurring":true}}"#,
        ),
        (
            "POST",
            "/tasks/abc",
            json!({"due_string":"every day","due_lang":"en"}),
            "",
        ),
        (
            "GET",
            "/tasks/abc",
            Value::Null,
            r#"{"id":"abc","content":"New","priority":4,"due":{"date":"2026-07-29","string":"every day","lang":"en","is_recurring":true}}"#,
        ),
    ]);
    let modified = run(
        &[
            "--output-format",
            "json",
            "task",
            "todoist:abc",
            "mod",
            "title:New",
            "prio:A",
        ],
        &base,
    );
    assert_success(&modified);
    let postponed = run(
        &["--output-format", "json", "task", "todoist:abc", "postpone"],
        &base,
    );
    server.join().unwrap();
    assert_success(&postponed);
}

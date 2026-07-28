use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(2);

pub fn run(args: &[&str], base_url: &str) -> Output {
    run_with_env(args, base_url, &[])
}

pub fn run_with_env(args: &[&str], base_url: &str, env: &[(&str, &str)]) -> Output {
    let config_dir = tempfile::tempdir().unwrap();
    let config_path = config_dir.path().join("tt.toml");
    std::fs::write(
        &config_path,
        "[todoist]\ntoken_env = \"TODOIST_API_TOKEN\"\n",
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_tt"));
    command
        .args(args)
        .env("TT_CONFIG", config_path)
        .env("TODOIST_API_TOKEN", "test-token")
        .env("TT_TODOIST_API_BASE_URL", base_url)
        .env_remove("TT_PKMS_DB_ROOT")
        .env_remove("PKMS_DB_ROOT")
        .env("COLUMNS", "120");
    for (key, value) in env {
        command.env(key, value);
    }
    output_with_timeout(&mut command)
}

pub fn run_with_config_token(args: &[&str], base_url: &str) -> Output {
    let config_dir = tempfile::tempdir().unwrap();
    let config_path = config_dir.path().join("tt.toml");
    std::fs::write(&config_path, "[todoist]\ntoken = \"config-token\"\n").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_tt"));
    command
        .args(args)
        .env("TT_CONFIG", config_path)
        .env_remove("TODOIST_API_TOKEN")
        .env("TT_TODOIST_API_BASE_URL", base_url)
        .env_remove("TT_PKMS_DB_ROOT")
        .env_remove("PKMS_DB_ROOT");
    output_with_timeout(&mut command)
}

pub fn run_with_config(
    args: &[&str],
    base_url: &str,
    config: &str,
    env: &[(&str, &str)],
) -> Output {
    let config_dir = tempfile::tempdir().unwrap();
    let config_path = config_dir.path().join("tt.toml");
    std::fs::write(&config_path, config).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_tt"));
    command
        .args(args)
        .env("TT_CONFIG", config_path)
        .env("TT_TODOIST_API_BASE_URL", base_url)
        .env_remove("TT_PKMS_DB_ROOT")
        .env_remove("PKMS_DB_ROOT");
    for (key, value) in env {
        command.env(key, value);
    }
    output_with_timeout(&mut command)
}

fn output_with_timeout(command: &mut Command) -> Output {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().expect("failed to spawn tt");
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        if child.try_wait().expect("failed to poll tt").is_some() {
            return child
                .wait_with_output()
                .expect("failed to collect tt output");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let output = child
                .wait_with_output()
                .expect("failed to collect timed-out tt");
            panic!(
                "tt timed out\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn mock(
    responses: Vec<(&'static str, &'static str, &'static str)>,
) -> (String, thread::JoinHandle<()>) {
    mock_with_token(responses, "test-token")
}

pub fn mock_bodies(
    responses: Vec<(&'static str, &'static str, serde_json::Value, &'static str)>,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        for (method, path, expected_body, body) in responses {
            let mut stream = accept(&listener, method, path);
            let request = read_request(&mut stream, method, path);
            assert_request(&request, method, path, "test-token");
            if !expected_body.is_null() {
                let actual: serde_json::Value =
                    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
                assert_eq!(actual, expected_body);
            }
            respond(&mut stream, body);
        }
    });
    (base_url, handle)
}

pub fn mock_with_token(
    responses: Vec<(&'static str, &'static str, &'static str)>,
    token: &'static str,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        for (method, path, body) in responses {
            let mut stream = accept(&listener, method, path);
            let request = read_request(&mut stream, method, path);
            assert_request(&request, method, path, token);
            respond(&mut stream, body);
        }
    });
    (base_url, handle)
}

fn assert_request(request: &str, method: &str, path: &str, token: &str) {
    assert!(
        request.starts_with(&format!("{method} {path} HTTP/1.1")),
        "unexpected request: {request}"
    );
    assert!(
        request
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {token}")),
        "authorization header missing"
    );
}

fn respond(stream: &mut TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(response.as_bytes()).unwrap();
}

fn accept(listener: &TcpListener, method: &str, path: &str) -> TcpStream {
    let deadline = Instant::now() + ACCEPT_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => return stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "timed out waiting for {method} {path}"
                );
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("failed to accept {method} {path}: {error}"),
        }
    }
}

fn read_request(stream: &mut TcpStream, method: &str, path: &str) -> String {
    stream.set_read_timeout(Some(READ_TIMEOUT)).unwrap();
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let read = stream
            .read(&mut buffer)
            .unwrap_or_else(|error| panic!("failed to read {method} {path}: {error}"));
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if request_complete(&bytes) {
            break;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn request_complete(bytes: &[u8]) -> bool {
    let request = String::from_utf8_lossy(bytes);
    let Some((headers, body)) = request.split_once("\r\n\r\n") else {
        return false;
    };
    let length = headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|value| value.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    body.len() >= length
}

//! HTTP receipt fixtures only; no connection to a real Compasify instance.
use base64::{Engine, engine::general_purpose::STANDARD};
use integration_sdk::app_package as cpk;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn workspace() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cli-upload-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    root
}

fn cli(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_compasify-cli"));
    command
        .current_dir(root)
        .arg("app")
        .env("COMPASIFY_TOKEN", "local-test-only");
    command
}

fn fixture(listener: TcpListener, dev: bool) -> thread::JoinHandle<()> {
    listener.set_nonblocking(true).unwrap();
    thread::spawn(move || {
        let start = Instant::now();
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && start.elapsed() < Duration::from_secs(90) => {
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => panic!("mock did not receive upload: {error}"),
            }
        };
        socket.set_nonblocking(false).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut stream = BufReader::new(&socket);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(headers.len() < 8192 && stream.read_line(&mut headers).unwrap() > 0);
        }
        let path = if dev { "dev" } else { "publish" };
        assert!(headers.starts_with(&format!("POST /api/v1/system/apps/{path} HTTP/1.1")));
        let headers = headers.to_ascii_lowercase();
        assert!(headers.contains("authorization: bearer local-test-only\r\n"));
        let size = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert!(size < 6 * 1024 * 1024);
        let mut input = vec![0; size];
        stream.read_exact(&mut input).unwrap();
        let request: Value = serde_json::from_slice(&input).unwrap();
        let bytes = STANDARD.decode(request["cpk"].as_str().unwrap()).unwrap();
        let (id, mut version) = cpk::identity(&bytes).unwrap();
        if dev {
            assert!(cpk::verify(&bytes).is_err());
            assert_eq!(request["organization_id"], 71);
            assert_eq!(request["reset_data"], true);
            let value = request["version"].as_str().unwrap();
            assert!(
                value
                    .strip_prefix(&format!("{version}-dev."))
                    .unwrap()
                    .parse::<i64>()
                    .unwrap()
                    > 0
            );
            version = value.to_owned();
        } else {
            assert_eq!(request.as_object().unwrap().len(), 1);
            cpk::verify(&bytes).unwrap();
        }
        let state = if dev { "dev" } else { "pending" };
        let response = json!({"ok":true,"app":id,"version":version,"state":state,
            "digest":format!("sha256:{}",cpk::digest(&bytes)),"review_url":"/admin/system-apps"})
        .to_string();
        write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",response.len()).unwrap();
    })
}

#[test]
fn publish_refuses_unsigned_input_and_checks_signed_receipt() {
    let root = workspace();
    fs::write(root.join("compasify-app.json"),br#"{"manifest_version":1,"id":"notes","version":"1.0.0","targets":["wasm"],"contract":{"entry":"notes","input":"read","output":"text"},"capabilities":["issue:read"]}"#).unwrap();
    fs::write(root.join("component.wasm"), cpk::EMPTY_COMPONENT).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let bytes = cpk::pack(&root, None).unwrap();
    fs::write(root.join("unsigned.cpk"), &bytes).unwrap();
    let reject = cli(&root)
        .args(["publish", "--file", "unsigned.cpk", "--server", &origin])
        .output()
        .unwrap();
    assert!(!reject.status.success());
    assert!(String::from_utf8_lossy(&reject.stderr).contains("signed CPK1"));
    let signed = cpk::sign(&bytes, &cpk::generate_key().unwrap().0).unwrap();
    fs::create_dir(root.join("dist")).unwrap();
    fs::write(root.join("dist/notes-1.0.0.cpk"), &signed).unwrap();
    let receipt = fixture(listener, false);
    let output = cli(&root).args(["publish", "--server", &origin]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(!stdout.contains("local-test-only"));
    assert!(stdout.contains(&format!(
        "sha256:{} pending {origin}/admin/system-apps",
        cpk::digest(&signed)
    )));
    receipt.join().unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires cached Cargo dependencies and wasm32-wasip2, exercised by the guide job"]
fn dev_upload_is_an_unsigned_org_scoped_envelope_not_a_release() {
    let root = workspace();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/compasify-app-sdk");
    assert!(
        cli(&root)
            .args(["new", "trial-demo", "--sdk-path"])
            .arg(sdk)
            .status()
            .unwrap()
            .success()
    );
    let project = root.join("trial-demo");
    assert!(
        Command::new("cargo")
            .current_dir(&project)
            .args(["generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let receipt = fixture(listener, true);
    let output = cli(&project)
        .args([
            "dev",
            "--server",
            &origin,
            "--organization",
            "71",
            "--reset-data",
            "--once",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("trial-demo@1.0.0-dev."));
    assert!(!stdout.contains("local-test-only"));
    assert!(!project.join("dist").exists());
    receipt.join().unwrap();
    fs::remove_dir_all(root).unwrap();
}

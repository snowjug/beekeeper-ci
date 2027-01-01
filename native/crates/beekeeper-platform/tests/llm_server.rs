use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use beekeeper_platform::llm_server::unpack;
use sha2::{Digest as _, Sha256};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bk-llm-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The pin of a file: its size and SHA-256.
fn pin(file: &Path) -> (u64, String) {
    let bytes = fs::read(file).unwrap();
    let hash = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    (bytes.len() as u64, hash)
}

#[test]
fn only_the_pinned_archive_is_unpacked_whole_or_not_at_all() {
    let dir = folder("unpack");
    fs::create_dir(dir.join("llama")).unwrap();
    fs::write(dir.join("llama").join("llama-server"), "server").unwrap();
    let archive = dir.join("runtime.tar.gz");
    let packed = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&dir)
        .arg("llama")
        .status()
        .unwrap();
    assert!(packed.success());
    let (bytes, sha256) = pin(&archive);
    // What an earlier start unpacked is made anew.
    let into = dir.join("runtime");
    fs::create_dir_all(into.join("llama")).unwrap();
    fs::write(into.join("llama").join("llama-server"), "changed").unwrap();
    unpack(&archive, bytes, &sha256, &into).unwrap();
    assert_eq!(
        fs::read_to_string(into.join("llama").join("llama-server")).unwrap(),
        "server"
    );
    // Another file of its size is neither unpacked nor kept.
    fs::write(&archive, vec![0; bytes as usize]).unwrap();
    let other = dir.join("other");
    assert!(unpack(&archive, bytes, &sha256, &other).is_err());
    assert!(!other.exists());
    assert!(!archive.exists());
    // A pinned file that is no archive leaves nothing.
    fs::write(&archive, "not an archive").unwrap();
    let (bytes, sha256) = pin(&archive);
    assert!(unpack(&archive, bytes, &sha256, &other).is_err());
    assert!(!other.exists());
    fs::remove_dir_all(dir).unwrap();
}

/// A stand-in program for llama-server, written by another process: written here, it could still be held open by the
/// child of another test's thread when it is started, which fails ("Text file busy").
#[cfg(unix)]
fn stand_in(dir: &Path, script: &str) -> PathBuf {
    use std::io::Write as _;
    use std::process::Stdio;

    let program = dir.join("llama-server");
    let mut writer = Command::new("sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(&program)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    assert!(writer.wait().unwrap().success());
    program
}

/// One that answers /health on a port that it picks and names, and writes what it was started with.
#[cfg(unix)]
#[test]
fn the_server_is_waited_for_on_its_own_port_and_ended_with_it() {
    use std::time::Duration;

    use beekeeper_platform::llm_server::LlmServer;

    let dir = folder("server");
    let started = dir.join("args");
    let script = format!(
        "#!/usr/bin/env python3\nimport os, sys, http.server\n\
         open({started:?}, 'w').write('\\n'.join(sys.argv[1:] + [os.environ['LLAMA_API_KEY']]))\n\
         class H(http.server.BaseHTTPRequestHandler):\n    def do_GET(self):\n        self.send_response(200)\n        self.end_headers()\n    def log_message(self, *a):\n        pass\n\
         server = http.server.HTTPServer(('127.0.0.1', 0), H)\n\
         print('0.00.001 I srv  server_on_li: listening on http://127.0.0.1:%d' % server.server_port, file=sys.stderr, flush=True)\n\
         server.serve_forever()\n",
        started = started.to_str().unwrap()
    );
    let program = stand_in(&dir, &script);
    let model = dir.join("model.gguf");
    let mut server = LlmServer::start(&program, &model, None).unwrap();
    assert!(server.wait_ready(Duration::from_secs(60)));
    let mut lines: Vec<String> = fs::read_to_string(&started)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let env_key = lines.pop().unwrap();
    let after = |flag: &str| lines[lines.iter().position(|a| a == flag).unwrap() + 1].clone();
    assert_eq!(after("--host"), "127.0.0.1");
    assert_eq!(after("--port"), "0");
    assert_eq!(after("-m"), model.to_string_lossy());
    if !cfg!(target_os = "macos") {
        assert_eq!(after("--device"), "none");
    }
    // The key is in the environment, never on the command line.
    assert_eq!(env_key, server.key());
    assert_eq!(server.key().len(), 64);
    assert!(!lines.iter().any(|line| line.contains(server.key())));
    let port: u16 = server
        .base_url()
        .trim_start_matches("http://127.0.0.1:")
        .trim_end_matches("/v1")
        .parse()
        .unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());
    drop(server);
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    fs::remove_dir_all(dir).unwrap();
}

/// One that loads and names no port is not ready, and can be stopped from outside.
#[cfg(unix)]
#[test]
fn a_server_that_loads_can_be_stopped() {
    use std::time::{Duration, Instant};

    use beekeeper_platform::llm_server::LlmServer;

    let dir = folder("loading");
    let program = stand_in(&dir, "#!/bin/sh\nexec sleep 60\n");
    let mut server = LlmServer::start(&program, &dir.join("model.gguf"), Some("Vulkan0")).unwrap();
    let stopper = server.stopper();
    let stopping = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        stopper.stop();
    });
    let started = Instant::now();
    assert!(!server.wait_ready(Duration::from_secs(60)));
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(!server.running());
    stopping.join().unwrap();
    fs::remove_dir_all(dir).unwrap();
}

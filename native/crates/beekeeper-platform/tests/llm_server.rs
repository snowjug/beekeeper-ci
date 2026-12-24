use std::fs;
use std::path::PathBuf;
use std::process::Command;

use beekeeper_platform::llm_server::unpack;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bk-llm-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_archive_is_unpacked_whole_or_not_at_all() {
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
    let into = dir.join("runtime");
    unpack(&archive, &into).unwrap();
    assert_eq!(
        fs::read_to_string(into.join("llama").join("llama-server")).unwrap(),
        "server"
    );
    fs::write(&archive, "not an archive").unwrap();
    let other = dir.join("other");
    assert!(unpack(&archive, &other).is_err());
    assert!(!other.exists());
    fs::remove_dir_all(dir).unwrap();
}

/// A stand-in for llama-server: answers /health on the port it is given, and writes what it was started with.
#[cfg(unix)]
#[test]
fn the_server_is_waited_for_and_ended_with_it() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::Duration;

    use beekeeper_platform::llm_server::LlmServer;

    let dir = folder("server");
    let program = dir.join("llama-server");
    let started = dir.join("args");
    let script = format!(
        "#!/usr/bin/env python3\nimport sys, http.server\nopen({started:?}, 'w').write('\\n'.join(sys.argv[1:]))\n\
         port = int(sys.argv[sys.argv.index('--port') + 1])\n\
         class H(http.server.BaseHTTPRequestHandler):\n    def do_GET(self):\n        self.send_response(200)\n        self.end_headers()\n    def log_message(self, *a):\n        pass\n\
         http.server.HTTPServer(('127.0.0.1', port), H).serve_forever()\n",
        started = started.to_str().unwrap()
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let model = dir.join("model.gguf");
    let mut server = LlmServer::start(&program, &model).unwrap();
    assert!(server.wait_ready(Duration::from_secs(60)));
    let args: Vec<String> = fs::read_to_string(&started)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let after = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
    assert_eq!(after("--host"), "127.0.0.1");
    assert_eq!(after("--api-key"), server.key());
    assert_eq!(server.key().len(), 64);
    assert_eq!(
        server.base_url(),
        format!("http://127.0.0.1:{}/v1", after("--port"))
    );
    assert_eq!(after("-m"), model.to_string_lossy());
    let address = server.base_url();
    drop(server);
    let port: u16 = address
        .trim_start_matches("http://127.0.0.1:")
        .trim_end_matches("/v1")
        .parse()
        .unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    fs::remove_dir_all(dir).unwrap();
}

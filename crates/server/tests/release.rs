//! The folder a release unpacks to: the executable with the built editor beside it.
mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};

use common::*;

fn get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("the service");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .expect("a request");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("a response");
    response
}

#[test]
fn serves_the_editor_beside_the_executable_and_keeps_projects_in_the_users_folder() {
    let folder = TempDir::new("pixelator-release");
    let release = folder.path().join("release");
    let home = folder.path().join("home");
    std::fs::create_dir_all(release.join("web")).expect("the release folder");
    std::fs::create_dir_all(&home).expect("the home folder");
    std::fs::write(release.join("web").join("index.html"), "the editor").expect("a page");
    let executable = release.join(format!("pixelator{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_pixelator"), &executable).expect("a copy");
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();

    let mut child = Command::new(&executable)
        .env("PORT", port.to_string())
        .env("LOCALAPPDATA", &home)
        .env("XDG_DATA_HOME", &home)
        .env("HOME", &home)
        .env_remove("PIXELATOR_ROOT")
        .env_remove("PIXELATOR_DATA_DIR")
        .stdout(Stdio::piped())
        .spawn()
        .expect("the release");
    let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let ready = lines.next().and_then(Result::ok);
    let answers = ready
        .is_some()
        .then(|| (get(port, "/"), get(port, "/api/health")));
    let _ = child.kill();
    let _ = child.wait();

    let (page, health) = answers.expect("the service starts");
    assert!(page.ends_with("the editor"), "{page}");
    let data = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        home
    }
    .join("Pixelator");
    assert!(data.join("pixelator.sqlite").is_file(), "{health}");
    assert!(!release.join("data").exists());
}

//! The installed binary: command line, environment variables and existing installations.

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
};

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// Starts the server with nothing but these variables set and returns its address.
fn start(dir: &Path, args: &[&str], vars: &[(&str, &str)]) -> (Process, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bopfin"));
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("BOPFIN_") || name.to_string_lossy().starts_with("SABLE_") {
            command.env_remove(name);
        }
    }
    command.args(args).envs(vars.iter().copied()).env("NO_COLOR", "1").env_remove("RUST_LOG").current_dir(dir);
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    let process = Process(child);
    let line = output.lines().map(Result::unwrap).find(|line| line.contains("listening on")).expect("it starts");
    assert!(line.contains("Bopfin"), "{line}");
    (process, line.rsplit(' ').next().unwrap().to_owned())
}

async fn status(url: &str) -> serde_json::Value {
    reqwest::get(format!("{url}/api/v1/system/status")).await.unwrap().json().await.unwrap()
}

#[tokio::test]
async fn is_configured_by_variables_with_either_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let new = [("BOPFIN_HOST", "127.0.0.1"), ("BOPFIN_PORT", "0"), ("BOPFIN_DATA_DIR", "new")];
    for args in [&["serve"][..], &[]] {
        let (_process, url) = start(dir.path(), args, &new);
        assert!(url.starts_with("http://127.0.0.1:"), "{url}");
        assert_eq!(status(&url).await["server_name"], "Bopfin");
    }
    assert!(dir.path().join("new/bopfin.db").exists());

    let old = [("SABLE_BIND", "127.0.0.1:0"), ("SABLE_DATA_DIR", "old")];
    let (_process, url) = start(dir.path(), &["serve"], &old);
    assert_eq!(status(&url).await["initialized"], false);
    assert!(dir.path().join("old/bopfin.db").exists());

    let both = [old.as_slice(), &[("BOPFIN_DATA_DIR", "preferred")]].concat();
    let _process = start(dir.path(), &[], &both);
    assert!(dir.path().join("preferred/bopfin.db").exists());
}

#[tokio::test]
async fn existing_installations_keep_their_data() {
    let dir = tempfile::tempdir().unwrap();
    let args = ["serve", "--host", "127.0.0.1", "--port", "0"];
    {
        let (_process, url) = start(dir.path(), &args, &[]);
        let user = serde_json::json!({ "username": "admin", "password": "correct horse battery" });
        let setup = reqwest::Client::new().post(format!("{url}/api/v1/setup")).json(&user).send().await.unwrap();
        assert_eq!(setup.status(), 201);
    }
    // What the same installation looked like before the rename.
    let old = dir.path().join("sable-data");
    std::fs::rename(dir.path().join("bopfin-data"), &old).unwrap();
    for suffix in ["", "-wal", "-shm"] {
        std::fs::rename(old.join(format!("bopfin.db{suffix}")), old.join(format!("sable.db{suffix}"))).ok();
    }
    let (_process, url) = start(dir.path(), &args, &[]);
    assert_eq!(status(&url).await["initialized"], true);
    assert!(!dir.path().join("bopfin-data").exists() && !old.join("bopfin.db").exists());
}

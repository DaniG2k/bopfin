//! `install.sh`, with everything it would fetch or connect to replaced by scripts.
#![cfg(unix)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

use common::script;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const INSTALLER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../install.sh");
const ASSET: &str = "bopfin-v1.2.3-x86_64-unknown-linux-gnu.tar.gz";

struct Sandbox {
    dir: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let this = Self { dir: tempfile::tempdir().unwrap() };
        for dir in ["bin", "release", "tmp", "prefix/bin"] {
            fs::create_dir_all(this.path(dir)).unwrap();
        }
        script(&this.path("bin/uname"), r#"[ "$1" = -m ] && echo x86_64 || echo Linux"#);
        // "Downloads" from the `release` folder.
        let curl = r#"while [ $# -gt 1 ]; do [ "$1" = -o ] && dest=$2; shift; done
cp "$SANDBOX/release/${1##*/}" "$dest""#;
        script(&this.path("bin/curl"), curl);
        script(&this.path("bin/ssh"), r#"for last; do :; done; printf '%s' "$last" > "$SANDBOX/ssh""#);
        this
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// Offers a release whose binary is this script.
    fn release(&self, body: &str) {
        script(&self.path("bopfin"), body);
        let archive = self.path("release").join(ASSET);
        let tar = Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(self.dir.path()).arg("bopfin").status();
        assert!(tar.unwrap().success());
        self.sums(&fs::read(archive).unwrap());
    }

    fn sums(&self, archive: &[u8]) {
        let sums = format!("{}  {ASSET}\n", hex::encode(Sha256::digest(archive)));
        fs::write(self.path("release/SHA256SUMS"), sums).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let path = format!("{}:{}", self.path("bin").display(), std::env::var("PATH").unwrap());
        let mut command = Command::new("sh");
        command.arg(INSTALLER).args(args).env("PATH", path).env("SANDBOX", self.dir.path());
        command.env("TMPDIR", self.path("tmp")).stdin(Stdio::null());
        command
    }

    fn install(&self) -> Output {
        let prefix = self.path("prefix");
        self.command(&["--no-systemd", "--version", "v1.2.3", "--prefix", prefix.to_str().unwrap()]).output().unwrap()
    }

    /// Nothing but this may be in the folder the binary goes to.
    fn assert_installed(&self, want: &[&str]) {
        let names = |dir: &Path| -> Vec<String> {
            fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
        };
        assert_eq!(names(&self.path("prefix/bin")), want);
        assert_eq!(names(&self.path("tmp")), [] as [&str; 0], "temporary files are left");
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn installs_a_verified_release() {
    let sandbox = Sandbox::new();
    sandbox.release("echo bopfin 1.2.3");
    let output = sandbox.install();
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("(bopfin 1.2.3)"));
    sandbox.assert_installed(&["bopfin"]);
}

#[test]
fn broken_releases_are_errors_and_keep_the_old_version() {
    let sandbox = Sandbox::new();
    let installed = sandbox.path("prefix/bin/bopfin");
    script(&installed, "echo old");
    let old = fs::read(&installed).unwrap();
    let refused = |message: &str| {
        let output = sandbox.install();
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
        assert!(!String::from_utf8_lossy(&output.stdout).contains("complete"));
        assert_eq!(fs::read(&installed).unwrap(), old);
        sandbox.assert_installed(&["bopfin"]);
    };

    // For another architecture, say.
    sandbox.release("exit 126");
    refused("does not run on this machine");

    // Cut off after the binary, which can then be extracted all the same.
    sandbox.release("echo bopfin 1.2.3");
    let archive = sandbox.path("release").join(ASSET);
    let mut bytes = fs::read(&archive).unwrap();
    bytes.truncate(bytes.len() - 6);
    fs::write(&archive, &bytes).unwrap();
    sandbox.sums(&bytes);
    refused("Could not extract");

    sandbox.sums(b"something else");
    refused("verification FAILED");
}

#[test]
fn values_reach_the_remote_shell_unchanged() {
    let sandbox = Sandbox::new();
    let (prefix, data) = ("/opt/it's; touch pwned", "/srv/$(id) `id` \"x\" \\ é");
    let output = sandbox.command(&["--ssh", "me@host", "--prefix", prefix, "--data-dir", data]).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let remote = fs::read_to_string(sandbox.path("ssh")).unwrap();
    let args = remote.strip_prefix("sh -s -- ").unwrap_or_else(|| panic!("{remote}"));
    // What a shell makes of it.
    let seen = Command::new("sh").arg("-c").arg(format!("printf '%s\\n' {args}")).output().unwrap();
    let seen = String::from_utf8(seen.stdout).unwrap();
    assert_eq!(seen.lines().collect::<Vec<_>>(), ["--prefix", prefix, "--data-dir", data]);
}

#[test]
fn dangerous_arguments_are_rejected() {
    let sandbox = Sandbox::new();
    for args in [
        &["--ssh", "-oProxyCommand=touch pwned"][..],
        &["--ssh", "me@host", "--port", "80\nExecStartPre=/bin/x"],
        &["--ssh", "me@host", "--version", "--upload-pack=x"],
        &["--ssh", "me@host", "--version", "v1/../../x"],
    ] {
        let output = sandbox.command(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {}", stderr(&output));
        assert!(!sandbox.path("ssh").exists(), "{args:?}");
    }
}

#[test]
fn signals_stop_the_installer() {
    let sandbox = Sandbox::new();
    sandbox.release("echo bopfin 1.2.3");
    // Slow enough to be interrupted, and successful after all.
    let curl = fs::read_to_string(sandbox.path("bin/curl")).unwrap();
    script(&sandbox.path("bin/curl"), &format!("touch \"$SANDBOX/started\"; sleep 1\n{curl}"));
    let prefix = sandbox.path("prefix");
    let args = ["--no-systemd", "--version", "v1.2.3", "--prefix", prefix.to_str().unwrap()];
    for (signal, code) in [(libc::SIGTERM, 143), (libc::SIGINT, 130)] {
        let mut child = sandbox.command(&args).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        while !sandbox.path("started").exists() {
            std::thread::sleep(Duration::from_millis(10));
        }
        // SAFETY: a child of this process that has not been waited for.
        unsafe { libc::kill(child.id() as libc::pid_t, signal) };
        assert_eq!(child.wait().unwrap().code(), Some(code));
        sandbox.assert_installed(&[]);
        fs::remove_file(sandbox.path("started")).unwrap();
    }
}

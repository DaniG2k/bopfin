//! Generates a static table of web assets that is compiled into the binary.
//!
//! When `../web/dist/index.html` exists the whole SPA is embedded; otherwise the
//! placeholder in `fallback_web/` is used, so `cargo build` never depends on the
//! frontend having been built first.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
            out.push(path);
        }
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = manifest.join("../web/dist");
    // A missing path makes Cargo re-run this script until the directory appears,
    // which is exactly what is needed to notice a freshly built frontend.
    println!("cargo:rerun-if-changed={}", dist.join("index.html").display());

    let has_dist = dist.join("index.html").is_file();
    let root = if has_dist { dist } else { manifest.join("fallback_web") };
    let root = root.canonicalize().expect("web asset directory");

    let mut files = Vec::new();
    collect(&root, &mut files);
    files.sort();

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("web_assets.rs");
    let mut out = fs::File::create(out).unwrap();
    writeln!(out, "pub const IS_FALLBACK: bool = {};", !has_dist).unwrap();
    writeln!(out, "pub static ASSETS: &[(&str, &[u8])] = &[").unwrap();
    for file in files {
        let name = file
            .strip_prefix(&root)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        writeln!(out, "    ({name:?}, include_bytes!({:?})),", file.to_str().unwrap()).unwrap();
    }
    writeln!(out, "];").unwrap();
}

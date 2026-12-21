use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn main() {
    let pkg = env!("CARGO_PKG_VERSION");
    let version = git(&["describe", "--tags", "--match", "v[0-9]*"]).unwrap_or_else(|| format!("v{pkg}"));
    let commit = git(&["rev-parse", "HEAD"]).unwrap_or_default();
    let date = git(&["log", "-1", "--format=%cI"]).unwrap_or_default();
    println!("cargo:rustc-env=AZC_VERSION={version}");
    println!("cargo:rustc-env=AZC_COMMIT={commit}");
    println!("cargo:rustc-env=AZC_COMMIT_DATE={date}");
    println!("cargo:rustc-env=AZC_TARGET={}", std::env::var("TARGET").unwrap_or_default());
    for path in [".git/HEAD", ".git/refs/tags", ".git/refs/heads", ".git/packed-refs"] {
        if std::path::Path::new(path).exists() {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}

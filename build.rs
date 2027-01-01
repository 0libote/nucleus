use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    if !std::path::Path::new(".git").exists() {
        return;
    }
    for name in ["HEAD", "packed-refs", "refs/heads/main"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name])
            && std::path::Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    if git(&["branch", "--show-current"]).as_deref() == Some("main")
        && let Some(sha) = git(&["rev-parse", "HEAD"])
    {
        println!("cargo:rustc-env=NUCLEUS_MAIN_SHA={sha}");
    }
}

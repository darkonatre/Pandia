fn main() {
    slint_build::compile("ui/app.slint").expect("compilation Slint");

    // Hash court du commit compilé, affiché à côté de la version :
    // l'utilisateur sait exactement quelle version tourne.
    let hash = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "inconnu".into());
    println!("cargo:rustc-env=PANDIA_GIT_HASH={hash}");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/heads/main");
}

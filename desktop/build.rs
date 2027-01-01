use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let engine_dir = manifest_dir.join("../engine");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let lib_path = out_dir.join("libskissa_png.a");

    // Re-run whenever any Blood source file changes
    if let Ok(entries) = std::fs::read_dir(&engine_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "blood") {
                println!("cargo:rerun-if-changed={}", p.display());
            }
        }
    }
    println!("cargo:rerun-if-changed={}", engine_dir.join("package.lock").display());

    // Locate `blood` binary on PATH or ~/.blood/bin/blood
    let blood = env::var("BLOOD_BIN").ok().or_else(|| {
        let home = env::var("HOME").ok()?;
        let candidate = PathBuf::from(home).join(".blood/bin/blood");
        candidate.exists().then(|| candidate.to_string_lossy().into_owned())
    }).unwrap_or_else(|| "blood".to_owned());

    let status = Command::new(&blood)
        .current_dir(&engine_dir)
        .args([
            "build",
            "skissa_png",
            "--emit",
            "staticlib",
            "--release",
            "-o",
            lib_path.to_str().unwrap(),
        ])
        .status()
        .unwrap_or_else(|e| panic!("failed to run `{blood}` to build Blood staticlib: {e}"));

    assert!(
        status.success(),
        "blood build --emit staticlib failed with status {status}"
    );

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=skissa_png");
    #[cfg(target_os = "linux")]
    {
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=pthread");
    }
}

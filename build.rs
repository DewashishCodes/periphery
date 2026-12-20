// Builds the exe icon and version details into periphery.exe with windres,
// which ships with MinGW next to the linker named in .cargo/config.toml.
// Set WINDRES to use a copy somewhere else.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/periphery.rc");
    println!("cargo:rerun-if-changed=assets/app/periphery-app.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("resources.o");
    let windres =
        env::var("WINDRES").unwrap_or_else(|_| "C:/winlibs/mingw64/bin/windres.exe".to_string());
    // Run inside assets/ so windres only sees short relative paths.
    let built = Command::new(windres)
        .current_dir("assets")
        .args(["periphery.rc", "-O", "coff", "-o"])
        .arg(&out)
        .status()
        .map_or(false, |s| s.success());
    if built {
        println!("cargo:rustc-link-arg-bins={}", out.display());
    } else {
        println!("cargo:warning=windres did not run: building without the exe icon");
    }
}

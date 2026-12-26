//! The C API from C (`tests/c/api_check.c`): compiled with MSVC against `include/wipper_sdk.h`
//! and linked to the DLL cargo built for these tests, then run.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// `target/<profile>/deps`, where the test runs: `cargo test` puts the library here. The copy in the
/// folder above is of the last `cargo build`, maybe an old one.
fn built() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn the_c_api_works_from_c() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let built = built();
    let import = built.join("wipper_sdk.dll.lib");
    assert!(
        import.is_file(),
        "no {}: build the cdylib first",
        import.display()
    );
    let out = std::env::temp_dir().join(format!("wipper-sdk-c-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();

    let target = format!("{}-pc-windows-msvc", std::env::consts::ARCH);
    let mut compiler = cc::Build::new()
        .target(&target)
        .host(&target)
        .opt_level(0)
        .cargo_metadata(false)
        .get_compiler()
        .to_command();
    compiler
        .args(["/nologo", "/std:c11", "/W4", "/WX", "/Fe:api_check.exe"])
        .arg(format!("/I{}", crate_dir.join("include").display()))
        .arg(crate_dir.join("tests").join("c").join("api_check.c"))
        .arg(&import)
        .current_dir(&out);
    let compiled = compiler.output().unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stdout)
    );

    // The DLL is found next to the cargo outputs.
    let path = std::env::join_paths(std::iter::once(built.clone()).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let run = Command::new(out.join("api_check.exe"))
        .env("PATH", path)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{printed}");
    assert_eq!(printed.trim(), "ok");
    std::fs::remove_dir_all(out).unwrap();
}

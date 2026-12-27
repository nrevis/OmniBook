use std::{env, path::PathBuf, process::Command};

fn main() {
    let assets = if std::path::Path::new("icon.rc").exists() {
        "."
    } else {
        ".."
    };
    println!("cargo:rerun-if-changed={assets}/icon.rc");
    println!("cargo:rerun-if-changed={assets}/icon.ico");
    println!("cargo:rerun-if-env-changed=LLVM_RC");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("book.res");
    let native = cfg!(windows);
    let compiler = env::var_os("LLVM_RC").unwrap_or_else(|| {
        if native {
            "rc.exe".into()
        } else if std::path::Path::new("/opt/homebrew/opt/llvm/bin/llvm-rc").is_file() {
            "/opt/homebrew/opt/llvm/bin/llvm-rc".into()
        } else {
            "llvm-rc".into()
        }
    });
    let mut rc = Command::new(compiler);
    if !native {
        rc.arg("/no-preprocess");
    }
    let status = rc
        .current_dir(assets)
        .arg("/fo")
        .arg(&out)
        .arg("icon.rc")
        .status()
        .expect("Windows resource compiler");
    assert!(status.success(), "Cannot compile icon.rc");
    println!("cargo:rustc-link-arg={}", out.display());
}

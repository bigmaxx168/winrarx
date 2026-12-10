//! Embeds the application icon and version information into the executable
//! through windres (the GNU toolchain ships it next to the linker).

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let rc = manifest.join("assets").join("winrarx.rc");
    let ico = manifest.join("assets").join("winrarx.ico");
    println!("cargo:rerun-if-changed={}", rc.display());
    println!("cargo:rerun-if-changed={}", ico.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj = out_dir.join("winrarx_resource.o");
    let windres = env::var("WINDRES").unwrap_or_else(|_| "windres".to_string());
    let built = Command::new(&windres)
        .args(["-O", "coff", "-i"])
        .arg(&rc)
        .arg("-o")
        .arg(&obj)
        .status();

    match built {
        Ok(status) if status.success() && obj.exists() => {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
        }
        Ok(status) => {
            println!("cargo:warning=windres failed ({}); the exe has no icon resource", status);
        }
        Err(e) => {
            println!("cargo:warning=windres not found ({}); the exe has no icon resource", e);
        }
    }
}

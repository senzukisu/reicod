//! Puts the release `reicod.exe` inside the installer.
//! Build the app first: `cargo build --release -p reicod-app`,
//! or point `REICOD_SETUP_PAYLOAD` at another build.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=REICOD_SETUP_PAYLOAD");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let payload = std::env::var_os("REICOD_SETUP_PAYLOAD")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target/release/reicod.exe"));
    println!("cargo:rerun-if-changed={}", payload.display());

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("reicod.exe");
    match std::fs::copy(&payload, &out) {
        Ok(_) => {}
        Err(_) => {
            println!(
                "cargo:warning=no {} yet: the installer will have nothing to install",
                payload.display()
            );
            std::fs::write(&out, b"").unwrap();
        }
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../../assets/icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("../../assets/icon.ico", "1");
        res.set("ProductName", "ReiCod Setup");
        res.set("FileDescription", "ReiCod Setup");
        res.compile().expect("failed to embed the icon");
    }
}

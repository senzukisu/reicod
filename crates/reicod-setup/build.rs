//! Puts the release `reicod.exe` inside the installer, gzipped.
//! Build the app first: `cargo build --release -p reicod-app`,
//! or point `REICOD_SETUP_PAYLOAD` at another build.

use std::io::Write;
use std::path::PathBuf;

use flate2::write::GzEncoder;
use flate2::Compression;

fn main() {
    println!("cargo:rerun-if-env-changed=REICOD_SETUP_PAYLOAD");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let payload = std::env::var_os("REICOD_SETUP_PAYLOAD")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target/release/reicod.exe"));
    println!("cargo:rerun-if-changed={}", payload.display());

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("reicod.exe.gz");
    let mut len = 0;
    match std::fs::read(&payload) {
        Ok(exe) => {
            let mut gz = GzEncoder::new(Vec::new(), Compression::best());
            gz.write_all(&exe).unwrap();
            std::fs::write(&out, gz.finish().unwrap()).unwrap();
            len = exe.len();
        }
        Err(_) => {
            println!(
                "cargo:warning=no {} yet: the installer will have nothing to install",
                payload.display()
            );
            std::fs::write(&out, b"").unwrap();
        }
    }
    println!(
        "cargo:rustc-env=REICOD_EXE_MB={}",
        len.div_ceil(1024 * 1024)
    );

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../../assets/icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("../../assets/icon.ico", "1");
        res.set("ProductName", "ReiCod Setup");
        res.set("FileDescription", "ReiCod Setup");
        res.compile().expect("failed to embed the icon");
    }
}

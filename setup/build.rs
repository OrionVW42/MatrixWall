// Windows manifest (DPI awareness, Windows 7-11) for the installer.
use embed_manifest::manifest::{DpiAwareness, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest(
            new_manifest("MatrixWall.Setup")
                .supported_os(SupportedOS::Windows7..=SupportedOS::Windows10)
                .dpi_awareness(DpiAwareness::PerMonitorV2),
        )
        .expect("unable to embed manifest");
    }
    // The app to install: dist\MatrixWall.exe, built and stamped by `cargo ship`.
    if std::env::var_os("MW_APP_EXE").is_none() {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        println!("cargo:rustc-env=MW_APP_EXE={dir}\\..\\dist\\MatrixWall.exe");
    }
    println!("cargo:rerun-if-env-changed=MW_APP_EXE");
    println!("cargo:rerun-if-changed=build.rs");
}

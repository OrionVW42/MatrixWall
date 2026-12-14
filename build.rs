// Embed a Windows application manifest. Without one that declares Windows
// 8-11 support, Windows ignores WS_EX_LAYERED on child windows, and on
// Windows 11 24H2+ the wallpaper is a layered child of Progman: no manifest
// means an invisible wallpaper. Also opts in to per-monitor DPI awareness.
use embed_manifest::manifest::{DpiAwareness, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest(
            new_manifest("MatrixWall")
                .supported_os(SupportedOS::Windows7..=SupportedOS::Windows10)
                .dpi_awareness(DpiAwareness::PerMonitorV2),
        )
        .expect("unable to embed manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

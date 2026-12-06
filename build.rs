//! Compiles the Discord application ID into the app, from the environment or the gitignored `.env`
//! at the repository root. Release builds get it from the `DISCORD_APPLICATION_ID` repository
//! secret; without one, Discord Rich Presence is left out.
//!
//! Windows builds also get the app icon and file details embedded in the executable.
use std::path::Path;

const APPLICATION_ID: &str = "DISCORD_APPLICATION_ID";
/// Resource ID GPUI loads the window class icon from.
const ICON_RESOURCE_ID: &str = "1";

fn main() {
    let env_file = Path::new(env!("CARGO_MANIFEST_DIR")).join(".env");
    println!("cargo:rerun-if-changed={}", env_file.display());
    println!("cargo:rerun-if-env-changed={APPLICATION_ID}");
    // Values already in the environment win over the file.
    if env_file.exists() {
        dotenvy::from_path(&env_file).expect("could not read .env");
    }
    if let Some(id) = std::env::var(APPLICATION_ID)
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
    {
        println!("cargo:rustc-env={APPLICATION_ID}={id}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}

/// Embed the icon Explorer, the taskbar, and new windows show, and the file's product details.
fn embed_windows_resources() {
    println!("cargo:rerun-if-changed=assets/logo.ico");
    let mut resources = winresource::WindowsResource::new();
    resources
        .set_icon_with_id("assets/logo.ico", ICON_RESOURCE_ID)
        .set("ProductName", "Viper Music")
        .set("FileDescription", "Viper Music");
    resources
        .compile()
        .expect("could not embed the Windows icon and file details");
}

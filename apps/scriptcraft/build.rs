//! Embeds the application icon and product name in the Windows executable.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/storycraft.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set_icon("assets/storycraft.ico")
        .set("ProductName", "StoryCraft")
        .set("FileDescription", "StoryCraft")
        .compile()
}

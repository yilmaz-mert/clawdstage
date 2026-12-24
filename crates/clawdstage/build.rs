//! Puts the icons and the manifest into the programs.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=icons");
    println!("cargo::rerun-if-changed=app.manifest");
    winresource::WindowsResource::new()
        .set_icon_with_id("icons/clawd.ico", "1")
        .set_icon_with_id("icons/clawd-paused.ico", "2")
        .set_manifest_file("app.manifest")
        .set("ProductName", "ClawdStage")
        .set("FileDescription", "ClawdStage")
        .compile()
}

// Embeds the manifest (common controls v6) and the exe icon.
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    embed_manifest(new_manifest("PhoneSink")).expect("unable to embed manifest");
    winresource::WindowsResource::new()
        .set_icon("assets/app.ico")
        .compile()
        .expect("unable to embed icon");
    println!("cargo:rerun-if-changed=build.rs");
}

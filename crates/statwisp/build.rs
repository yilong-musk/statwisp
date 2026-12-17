use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // Layered child windows require a Windows 8 or newer compatibility declaration.
        embed_manifest(new_manifest("StatWisp")).expect("Cannot embed the application manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

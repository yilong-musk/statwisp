#[cfg(feature = "desktop")]
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    build_labels();
    #[cfg(feature = "desktop")]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // Layered child windows require a Windows 8 or newer compatibility declaration.
        embed_manifest(new_manifest("StatWisp")).expect("Cannot embed the application manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

fn build_labels() {
    use std::{env, fmt::Write, fs, path::PathBuf};

    let mut code = String::new();
    for (locale, constant) in [("en", "EN"), ("zh-CN", "ZH_CN"), ("zh-TW", "ZH_TW")] {
        let path = format!("locales/{locale}.toml");
        println!("cargo:rerun-if-changed={path}");
        let source = fs::read_to_string(&path).expect("Cannot read UI glossary");
        let labels = toml_edit::Document::parse(source).expect("Invalid UI glossary");
        if locale == "en" {
            code.push_str("pub struct Labels {\n");
            for (key, _) in labels.iter() {
                writeln!(code, "pub {key}: &'static str,").expect("write field");
            }
            code.push_str("}\n");
        }
        writeln!(code, "static {constant}: Labels = Labels {{").expect("write glossary");
        for (key, value) in labels.iter() {
            let text = value.as_str().expect("Expected a UI string");
            assert!(!text.trim().is_empty(), "Empty label {key} in {path}");
            writeln!(code, "{key}: {text:?},").expect("write label");
        }
        code.push_str("};\n");
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Missing build directory"));
    fs::write(output.join("labels.rs"), code).expect("Cannot write UI labels");
}

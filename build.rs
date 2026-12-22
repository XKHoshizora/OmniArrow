fn main() {
    generate_messages();
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=web/dist-native");
    assert!(
        std::path::Path::new("web/dist/index.html").is_file(),
        "Build the embedded console first. Run `npm ci --prefix web` and `npm run build --prefix web`."
    );
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("web/dist-native/omniarrow.ico")
            .append_rc_content(
                r#"101 CURSOR "web/dist-native/canvas-arrow.cur"
102 CURSOR "web/dist-native/canvas-point.cur"
103 CURSOR "web/dist-native/canvas-hold.cur"
104 CURSOR "web/dist-native/canvas-blocked.cur""#,
            )
            .set("ProductName", "Omni Arrow")
            .set("FileDescription", "Omni Arrow")
            .compile()
            .expect("Unable to build Windows icon resources");
    }
}

// Rust and the optional browser console use one catalogue. A missing
// translation or an inconsistent numbered slot fails the build.
fn generate_messages() {
    use std::{collections::BTreeMap, fmt::Write, fs, path::PathBuf};
    const CATALOG: &str = "locales/messages.json";
    println!("cargo:rerun-if-changed={CATALOG}");
    let rows: BTreeMap<String, [String; 3]> =
        serde_json::from_slice(&fs::read(CATALOG).expect("missing language catalogue"))
            .expect("each message needs Chinese, English and Japanese");
    let mut output = String::new();
    for (name, values) in rows {
        assert!(
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit())
        );
        let count = values[0].matches('{').count();
        for v in &values {
            assert!(
                !v.trim().is_empty()
                    && v.matches('{').count() == count
                    && v.matches('}').count() == count
                    && (0..count).all(|i| v.contains(&format!("{{{i}}}"))),
                "inconsistent message {name}"
            );
        }
        if count == 0 {
            writeln!(
                output,
                "pub fn {name}() -> &'static str {{ {values:?}[super::index()] }}"
            )
            .unwrap();
        } else {
            let args = (0..count)
                .map(|i| format!("arg{i}: impl std::fmt::Display"))
                .collect::<Vec<_>>()
                .join(",");
            let names = (0..count)
                .map(|i| format!("arg{i}"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(
                output,
                "pub fn {name}({args}) -> String {{ match super::index() {{"
            )
            .unwrap();
            for (i, v) in values.iter().enumerate() {
                writeln!(output, "{i} => format!({v:?},{names}),").unwrap();
            }
            output.push_str("_ => unreachable!(), } }\n");
        }
    }
    fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("messages.rs"),
        output,
    )
    .unwrap();
}

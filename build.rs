fn main() {
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=web/dist-native");
    assert!(
        std::path::Path::new("web/dist/index.html").is_file(),
        "Build the embedded console first. Run `npm ci --prefix web` and `npm run build --prefix web`."
    );
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("web/dist-native/omniarrow.ico")
            .set("ProductName", "Omni Arrow")
            .set("FileDescription", "Omni Arrow")
            .compile()
            .expect("Unable to build Windows icon resources");
    }
}

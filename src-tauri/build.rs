fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=app.manifest");

    let manifest = include_str!("app.manifest");
    let attrs = tauri_build::Attributes::new()
        .windows_attributes(
            tauri_build::WindowsAttributes::new()
                .app_manifest(manifest)
                .window_icon_path("icons/icon.ico"),
        );

    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}

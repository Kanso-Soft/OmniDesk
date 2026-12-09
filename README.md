# OmniDesk

OmniDesk lets you switch between separate Win32 desktops in the current Windows session. Use it to keep a group of windows on a dedicated desktop, preview your workspaces, and return to the previous one.

The Rust backend manages `HDESK` handles and uses Windows Job Objects for processes it owns. Separate desktops provide workspace separation. Apps still run under your Windows account and retain that account’s permissions.

## Build on Windows

Install Rust, MSVC Build Tools, WebView2, and the Tauri 2 Cargo CLI (`cargo install tauri-cli --version '^2' --locked`). Then run:

```powershell
cargo tauri dev
cargo tauri build
```

The frontend is served from `src/` with no JavaScript build step. Build and test the Rust backend with `cargo test --manifest-path src-tauri/Cargo.toml --locked`. See [LICENSE](LICENSE).

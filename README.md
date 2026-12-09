# OmniDesk

OmniDesk is a modern take on [Microsoft Sysinternals Desktops](https://learn.microsoft.com/en-us/sysinternals/downloads/desktops). It uses separate Win32 desktops in the current Windows session. Open a workspace from the desktop picker or set separate shortcuts for creating and switching desktops.

Download [OmniDesk for Windows](https://github.com/Kanso-Soft/OmniDesk/releases/latest).

![OmniDesk options for configuring desktop shortcuts](docs/screenshots/overview.png)

*English frontend preview.*

## How it works

The Rust backend manages `HDESK` handles and uses Windows Job Objects to clean up the processes OmniDesk launches and owns. Apps on a separate desktop still run under your Windows account and retain that account’s permissions.

## Build on Windows

Install Rust, MSVC Build Tools, WebView2, and the Tauri 2 Cargo CLI (`cargo install tauri-cli --version '^2' --locked`). Then run:

```powershell
cargo tauri dev
cargo tauri build
```

The frontend is served from `src/` with no JavaScript build step. Build and test the Rust backend with `cargo test --manifest-path src-tauri/Cargo.toml --locked`. See [LICENSE](LICENSE).

# OmniDesk

OmniDesk creates separate Win32 desktops inside your Windows session. Open a workspace for testing an app or keep a second set of windows available while you work. The picker shows which desktop is active, and the tray and configurable hotkeys give you ways to switch without bringing up the picker first.

[Download OmniDesk for Windows](https://github.com/Kanso-Soft/OmniDesk/releases/latest).

![OmniDesk desktop picker with the active desktop, a saved session, and sandbox workspaces](docs/screenshots/overview.png)

## Working across desktops

Use Peek & Return to summon the picker from any desktop, then press the shortcut again or Escape to return. You can save a desktop's app list and ask OmniDesk to relaunch it later. Windows Job Objects let OmniDesk clean up the processes it launched and owns when you close a workspace.

Window Sandbox gives apps a separate desktop with the usual profile directories. Full Sandbox also supplies separate application-data and temporary directories to the processes it launches. Both modes run those apps with your Windows account's permissions.

## Build on Windows

Install Rust, MSVC Build Tools, WebView2, and the Tauri 2 Cargo CLI (`cargo install tauri-cli --version '^2' --locked`). Then run:

```powershell
cargo tauri dev
cargo tauri build
```

The frontend is served from `src/` with no JavaScript build step. Build and test the Rust backend with `cargo test --manifest-path src-tauri/Cargo.toml --locked`. See [LICENSE](LICENSE).

# WSLC Desktop

A desktop app for managing containers that run under **WSLC** (Windows Subsystem for Linux Containers) on Windows 11.

> **Unofficial.** This project is not affiliated with, endorsed by, or supported by Microsoft.

## What it does (MVP)

- Lists the Containers and Images in your WSLC Default Session, and updates live while the window is open.
- Start, stop, restart and delete Containers. Deleting asks for confirmation.
- Follows Container Logs (the last 1000 lines, then live), with search and timestamps.
- Shows `inspect` output for a Container.
- Pulls Images with progress, deletes Images, and runs a new Container from an Image (name, ports, env, volumes).
- Opens Published Ports in the browser.
- Keeps an icon in the tray. Closing the window hides it, and the app stops watching so the Session's VM can idle out.

Requires WSL **3.0.5 or later** (`wsl --update`).

## Layout

| Path | What |
| --- | --- |
| `crates/wslc` | Rust adapter around the `wslc` CLI. The only code that talks to WSLC ([ADR-0001](docs/adr/0001-talk-to-wslc-through-the-cli.md)). |
| `crates/wslc/fixtures` | Real `wslc` 3.0.5 output, used by the parser tests |
| `src-tauri` | Tauri 2 shell: commands, Session watcher, tray ([ADR-0002](docs/adr/0002-tauri-rust-svelte.md)) |
| `src` | Svelte UI |
| `GLOSSARY.md` | Domain language: Session, Default Session, Container, Image, … |

## Development

Prerequisites: Rust (stable, MSVC), Node.js LTS, Visual Studio C++ Build Tools, and WSL ≥ 3.0.5.

```powershell
npm install
npm run tauri dev
```

Tests:

```powershell
cargo test -p wslc                       # parsers, against recorded fixtures
cargo test -p wslc --features integration --test integration   # real wslc: pulls alpine:3.20, runs and removes a container
npm run check                            # Svelte / TypeScript
```

Build the installer (NSIS, per-user):

```powershell
npm run tauri build
```

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

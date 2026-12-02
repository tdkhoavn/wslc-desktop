# Tauri 2 with a Rust core and a Svelte UI

The app is built with Tauri 2: the WSLC adapter and app state live in Rust, and the UI is Svelte running in WebView2. We considered C# + WinUI 3, the natural choice given that Microsoft ships an official C# WSLC API. But that API cannot see the Default Session or list Containers, read logs or stream events (see ADR-0001), so its main advantage does not apply. Tauri keeps the core in Rust and gives access to web components we need, such as xterm.js for an exec/attach terminal and virtualised tables and log viewers.

## Considered Options

- **C# + WinUI 3**: native Fluent look and easy MSIX packaging, but no Rust, and a terminal would need an embedded WebView anyway.
- **Pure Rust UI (Slint / iced / egui)**: one binary with no web stack, but the log viewer, terminal and data tables would all have to be built from scratch.

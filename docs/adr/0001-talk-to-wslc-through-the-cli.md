# Talk to WSLC through the `wslc` CLI, not the WSLC SDK

The app drives WSLC by spawning `wslc.exe` with `--format json` (line-delimited JSON; empty output means an empty list) and long-running `wslc events` / `wslc logs -f` child processes, all behind one narrow adapter module. We chose this over the official `Microsoft.WSL.Containers` / `wslcsdk` API because, as of WSL 3.0.5, the SDK can only create its own Sessions (no way to open or enumerate the CLI's Default Session) and has no API to list Containers, read Container Logs, stream events or get stats. Going through the CLI means the app shows exactly the same Containers and Images the user sees in a terminal.

## Consequences

- JSON shapes come from CLI output, not a typed contract, and may change between WSL releases; the adapter owns parsing and must tolerate unknown fields.
- If a future SDK gains listing, logs, events and opening the Default Session, the adapter is the single place to swap in the SDK.

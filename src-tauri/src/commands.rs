use crate::AppState;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use wslc::{Container, ContainerAction, Image, LogLine, RunSpec, SessionState, Version, Wslc};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CmdError {
    pub code: Option<String>,
    pub message: String,
}

impl From<wslc::Error> for CmdError {
    fn from(e: wslc::Error) -> Self {
        match e {
            wslc::Error::Command { code, message } => Self { code, message },
            wslc::Error::NotInstalled => Self { code: Some("NOT_INSTALLED".into()), message: e.to_string() },
            e => Self { code: None, message: e.to_string() },
        }
    }
}

type CmdResult<T> = Result<T, CmdError>;

fn wslc(state: &AppState) -> CmdResult<&Wslc> {
    state.wslc.as_ref().ok_or_else(|| wslc::Error::NotInstalled.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum Environment {
    Ok { version: String },
    NotInstalled,
    TooOld { version: String, minimum: String },
    Error { message: String },
}

#[tauri::command]
pub async fn environment(state: State<'_, AppState>) -> CmdResult<Environment> {
    let Some(w) = &state.wslc else { return Ok(Environment::NotInstalled) };
    Ok(match w.version().await {
        Ok(v) if v >= Version::MINIMUM => Environment::Ok { version: v.to_string() },
        Ok(v) => Environment::TooOld { version: v.to_string(), minimum: Version::MINIMUM.to_string() },
        Err(e) => Environment::Error { message: e.to_string() },
    })
}

/// Current Default Session state; never starts the Session.
#[tauri::command]
pub async fn session_state(state: State<'_, AppState>) -> CmdResult<SessionState> {
    Ok(wslc(&state)?.session_state().await?)
}

#[tauri::command]
pub async fn session_start(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    wslc(&state)?.start_session().await?;
    state.watcher.restart(app);
    Ok(())
}

#[tauri::command]
pub async fn session_stop(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    // Stop watching first: a refresh racing with the terminate would start the Session again.
    state.watcher.stop();
    state.streams.stop_all();
    state.terminals.stop_all();
    let result = wslc(&state)?.stop_session().await;
    state.watcher.start(app);
    Ok(result?)
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub containers: Vec<Container>,
    pub images: Vec<Image>,
}

pub async fn read_snapshot(state: &AppState) -> CmdResult<Snapshot> {
    let w = wslc(state)?;
    let (containers, images) = tokio::join!(w.containers(), w.images());
    Ok(Snapshot { containers: containers?, images: images? })
}

/// Fresh container and image lists. Also called by the UI on focus, because
/// wslc emits no events for image changes made from a terminal.
#[tauri::command]
pub async fn snapshot(state: State<'_, AppState>) -> CmdResult<Snapshot> {
    read_snapshot(&state).await
}

#[tauri::command]
pub async fn container_action(state: State<'_, AppState>, id: String, action: String) -> CmdResult<()> {
    let action = match action.as_str() {
        "start" => ContainerAction::Start,
        "stop" => ContainerAction::Stop,
        "restart" => ContainerAction::Restart,
        "kill" => ContainerAction::Kill,
        other => return Err(CmdError { code: None, message: format!("unknown action {other}") }),
    };
    Ok(wslc(&state)?.container_action(&id, action).await?)
}

#[tauri::command]
pub async fn remove_container(state: State<'_, AppState>, id: String, force: bool) -> CmdResult<()> {
    Ok(wslc(&state)?.remove_container(&id, force).await?)
}

#[tauri::command]
pub async fn remove_image(state: State<'_, AppState>, reference: String, force: bool) -> CmdResult<()> {
    Ok(wslc(&state)?.remove_image(&reference, force).await?)
}

#[tauri::command]
pub async fn inspect(state: State<'_, AppState>, id: String) -> CmdResult<serde_json::Value> {
    Ok(wslc(&state)?.inspect(&id).await?)
}

/// The Run form as the UI sends it: the command is one line, as typed.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunForm {
    image: String,
    name: Option<String>,
    ports: Vec<String>,
    env: Vec<String>,
    volumes: Vec<String>,
    command: String,
}

fn split_command(line: &str) -> CmdResult<Vec<String>> {
    wslc::parse::split_command(line).map_err(|e| CmdError { code: None, message: format!("Command: {e}") })
}

/// Arguments the Run form's command line splits into, for the form's preview.
#[tauri::command]
pub fn preview_command(line: String) -> CmdResult<Vec<String>> {
    split_command(&line)
}

#[tauri::command]
pub async fn run_container(state: State<'_, AppState>, form: RunForm) -> CmdResult<String> {
    let spec = RunSpec {
        command: split_command(&form.command)?,
        image: form.image,
        name: form.name,
        ports: form.ports,
        env: form.env,
        volumes: form.volumes,
    };
    Ok(wslc(&state)?.run(&spec).await?)
}

/// Pulls an image, streaming progress lines to `on_line`; resolves when the pull ends.
#[tauri::command]
pub async fn pull_image(state: State<'_, AppState>, reference: String, on_line: Channel<LogLine>) -> CmdResult<()> {
    let mut stream = wslc(&state)?.pull(&reference)?;
    let mut last_error = None;
    while let Some(line) = stream.next().await {
        if line.source == wslc::LogSource::Stderr {
            last_error = Some(line.text.clone());
        }
        let _ = on_line.send(line);
    }
    match stream.wait().await {
        Some(0) => Ok(()),
        _ => Err(CmdError { code: None, message: last_error.unwrap_or_else(|| format!("Pulling {reference} failed")) }),
    }
}

/// Live streams (Container Logs) that the UI can cancel by ID.
#[derive(Default)]
pub struct Streams {
    next: AtomicU64,
    tasks: Mutex<HashMap<u64, JoinHandle<()>>>,
}

impl Streams {
    fn add(&self, task: JoinHandle<()>) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.tasks.lock().unwrap().insert(id, task);
        id
    }

    pub fn stop(&self, id: u64) {
        if let Some(t) = self.tasks.lock().unwrap().remove(&id) {
            t.abort();
        }
    }

    pub fn stop_all(&self) {
        for (_, t) in self.tasks.lock().unwrap().drain() {
            t.abort();
        }
    }
}

const LOG_TAIL: u32 = 1000;
const LOG_BATCH: usize = 500;
const LIVE_GAP: std::time::Duration = std::time::Duration::from_millis(30);
const BACKLOG_GAP: std::time::Duration = std::time::Duration::from_millis(150);
/// `--tail` counts lines across both streams, so this is generous.
const BACKLOG_MAX: usize = 2 * LOG_TAIL as usize;

/// Starts following a Container's logs; batches of lines go to `on_lines`.
/// Returns a stream ID for `stream_stop`.
#[tauri::command]
pub async fn logs_start(state: State<'_, AppState>, id: String, on_lines: Channel<Vec<LogLine>>) -> CmdResult<u64> {
    let mut stream = wslc(&state)?.follow_logs(&id, LOG_TAIL)?;
    let task = tauri::async_runtime::spawn(async move {
        // The backlog comes first, but stdout and stderr each arrive whole on their own
        // pipe. Collect it all (until both pipes go quiet) so it can be ordered as one.
        let mut backlog_done = false;
        while let Some(first) = stream.next().await {
            let (gap, max) = if backlog_done { (LIVE_GAP, LOG_BATCH) } else { (BACKLOG_GAP, BACKLOG_MAX) };
            backlog_done = true;
            let mut batch = vec![first];
            while batch.len() < max {
                match tokio::time::timeout(gap, stream.next()).await {
                    Ok(Some(l)) => batch.push(l),
                    _ => break,
                }
            }
            wslc::parse::sort_log_lines(&mut batch);
            if on_lines.send(batch).is_err() {
                break;
            }
        }
    });
    Ok(state.streams.add(task))
}

#[tauri::command]
pub fn stream_stop(state: State<'_, AppState>, stream: u64) {
    state.streams.stop(stream);
}

/// Opens the WSLC settings file the same way `wslc settings` does.
#[tauri::command]
pub async fn open_settings_file(state: State<'_, AppState>) -> CmdResult<()> {
    let exe = wslc(&state)?.exe().to_owned();
    std::process::Command::new(exe)
        .arg("settings")
        .spawn()
        .map(drop)
        .map_err(|e| CmdError { code: None, message: e.to_string() })
}

/// Runs `wsl --update` elevated (the user sees a UAC prompt) and waits for it.
#[tauri::command]
pub async fn run_wsl_update() -> CmdResult<()> {
    let status = tokio::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", "Start-Process wsl.exe -ArgumentList '--update' -Verb RunAs -Wait"])
        .status()
        .await
        .map_err(|e| CmdError { code: None, message: e.to_string() })?;
    if status.success() {
        Ok(())
    } else {
        Err(CmdError { code: None, message: "wsl --update was cancelled or failed".into() })
    }
}

/// Open interactive terminals (`exec -it`), by ID.
#[derive(Default)]
pub struct Terminals {
    next: AtomicU64,
    open: Mutex<HashMap<u64, std::sync::Arc<wslc::Tty>>>,
}

impl Terminals {
    fn get(&self, id: u64) -> Option<std::sync::Arc<wslc::Tty>> {
        self.open.lock().unwrap().get(&id).cloned()
    }

    pub fn stop_all(&self) {
        for (_, t) in self.open.lock().unwrap().drain() {
            t.kill();
        }
    }
}

/// Opens a terminal running `command` (shell-style quoting) in a running Container.
/// Output bytes go to `on_output`, then the exit code to `on_exit`. Returns a
/// terminal ID for `terminal_write`, `terminal_resize` and `terminal_stop`.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri commands take their arguments flat.
pub async fn terminal_start(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    command: String,
    rows: u16,
    cols: u16,
    on_output: Channel,
    on_exit: Channel<Option<u32>>,
) -> CmdResult<u64> {
    let command = wslc::parse::split_command(&command).map_err(|message| CmdError { code: None, message })?;
    if command.is_empty() {
        return Err(CmdError { code: None, message: "Enter a command to run, such as sh".into() });
    }
    let wslc::TtySession { tty, mut output, exit } = wslc(&state)?.exec_tty(&id, &command, rows, cols)?;
    let terminal = state.terminals.next.fetch_add(1, Ordering::Relaxed);
    state.terminals.open.lock().unwrap().insert(terminal, tty);
    tauri::async_runtime::spawn(async move {
        while let Some(bytes) = output.recv().await {
            let _ = on_output.send(tauri::ipc::InvokeResponseBody::Raw(bytes));
        }
        let code = exit.await.ok().flatten();
        app.state::<AppState>().terminals.open.lock().unwrap().remove(&terminal);
        let _ = on_exit.send(code);
    });
    Ok(terminal)
}

#[tauri::command]
pub fn terminal_write(state: State<'_, AppState>, terminal: u64, data: String) -> CmdResult<()> {
    match state.terminals.get(terminal) {
        Some(t) => Ok(t.write(data.as_bytes())?),
        None => Ok(()),
    }
}

#[tauri::command]
pub fn terminal_resize(state: State<'_, AppState>, terminal: u64, rows: u16, cols: u16) -> CmdResult<()> {
    match state.terminals.get(terminal) {
        Some(t) => Ok(t.resize(rows, cols)?),
        None => Ok(()),
    }
}

#[tauri::command]
pub fn terminal_stop(state: State<'_, AppState>, terminal: u64) {
    if let Some(t) = state.terminals.get(terminal) {
        t.kill();
    }
}

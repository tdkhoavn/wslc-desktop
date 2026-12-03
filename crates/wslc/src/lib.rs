//! The only place in the app that knows how to talk to WSLC (see docs/adr/0001).
//!
//! Everything goes through the `wslc` CLI against the user's Default Session.

mod job;
mod model;
pub mod parse;
mod stream;
#[cfg(windows)]
mod tty;

pub use model::*;
pub use stream::LineStream;
#[cfg(windows)]
pub use tty::{Tty, TtySession};

use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("wslc.exe was not found; WSL with container support is not installed")]
    NotInstalled,
    #[error("could not run wslc: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("{message}")]
    Command {
        /// Symbolic code such as `WSLC_E_CONTAINER_NOT_FOUND`, when wslc printed one.
        code: Option<String>,
        message: String,
    },
    #[error("unexpected wslc output: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
    Kill,
}

#[derive(Debug, Clone)]
pub struct Wslc {
    exe: PathBuf,
}

impl Wslc {
    /// Finds `wslc.exe`: on PATH first, then the WSL install directory.
    pub fn locate() -> Result<Self> {
        let candidates = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).map(|d| d.join("wslc.exe")).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .chain(std::env::var_os("ProgramFiles").map(|p| Path::new(&p).join("WSL").join("wslc.exe")));
        candidates.into_iter().find(|p| p.is_file()).map(Self::at).ok_or(Error::NotInstalled)
    }

    pub fn at(exe: impl Into<PathBuf>) -> Self {
        Self { exe: exe.into() }
    }

    pub fn exe(&self) -> &Path {
        &self.exe
    }

    fn command<I, S>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        let mut cmd = Command::new(&self.exe);
        cmd.args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    /// Runs wslc to completion and returns stdout, or the parsed error.
    async fn output<I, S>(&self, args: I) -> Result<String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        let child = self.command(args).spawn()?;
        job::adopt(&child);
        let out = child.wait_with_output().await?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.status.success() {
            Ok(stdout)
        } else {
            Err(parse::command_error(&String::from_utf8_lossy(&out.stderr), &stdout))
        }
    }

    pub async fn version(&self) -> Result<Version> {
        parse::version(&self.output(["version", "--format", "json"]).await?)
    }

    /// The name wslc gives the current user's Default Session.
    pub fn default_session_name() -> String {
        format!("wslc-cli-{}", std::env::var("USERNAME").unwrap_or_default())
    }

    /// Whether the Default Session is running. Safe to call at any time: it never starts it.
    pub async fn session_state(&self) -> Result<SessionState> {
        let info = self.output(["info", "--format", "json"]).await?;
        parse::session_state(&info, &Self::default_session_name())
    }

    /// Starts the Default Session. wslc has no explicit start command; any command that
    /// needs the Session creates it, so we use the cheapest one.
    pub async fn start_session(&self) -> Result<()> {
        self.output(["list", "--quiet"]).await.map(drop)
    }

    /// Terminates the Default Session's VM. Running Containers stop; Images and
    /// Containers persist in its storage.
    pub async fn stop_session(&self) -> Result<()> {
        self.output(["system", "session", "terminate"]).await.map(drop)
    }

    /// All Containers in the Default Session, running or not.
    pub async fn containers(&self) -> Result<Vec<Container>> {
        parse::containers(&self.output(["list", "--all", "--no-trunc", "--format", "json"]).await?)
    }

    pub async fn images(&self) -> Result<Vec<Image>> {
        parse::images(&self.output(["images", "--format", "json"]).await?)
    }

    pub async fn container_action(&self, id: &str, action: ContainerAction) -> Result<()> {
        let verb = match action {
            ContainerAction::Start => "start",
            ContainerAction::Stop => "stop",
            ContainerAction::Restart => "restart",
            ContainerAction::Kill => "kill",
        };
        self.output([verb, id]).await.map(drop)
    }

    pub async fn remove_container(&self, id: &str, force: bool) -> Result<()> {
        let mut args = vec!["remove"];
        if force {
            args.push("--force");
        }
        args.push(id);
        self.output(args).await.map(drop)
    }

    pub async fn remove_image(&self, reference: &str, force: bool) -> Result<()> {
        let mut args = vec!["rmi"];
        if force {
            args.push("--force");
        }
        args.push(reference);
        self.output(args).await.map(drop)
    }

    /// Raw `wslc inspect` JSON for one object (Docker Engine API shape).
    pub async fn inspect(&self, id: &str) -> Result<serde_json::Value> {
        let out = self.output(["inspect", id]).await?;
        let mut arr: Vec<serde_json::Value> =
            serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))?;
        arr.pop().ok_or_else(|| Error::Parse("inspect returned an empty array".into()))
    }

    /// Creates and starts a detached Container; returns its ID.
    pub async fn run(&self, spec: &RunSpec) -> Result<String> {
        Ok(self.output(run_args(spec)).await?.trim().to_owned())
    }

    /// Streams Session events until the stream is dropped.
    pub fn events(&self) -> Result<LineStream<Result<SessionEvent>>> {
        LineStream::spawn(self.command(["events", "--format", "json"]), |src, line| match src {
            LogSource::Stdout => Some(parse::event(line)),
            LogSource::Stderr => Some(Err(parse::command_error(line, ""))),
        })
    }

    /// Streams the last `tail` lines of Container Logs, then follows new output.
    /// Lines always carry timestamps: they are the only way to order stdout and
    /// stderr, which arrive on separate pipes (see `parse::sort_log_lines`).
    pub fn follow_logs(&self, id: &str, tail: u32) -> Result<LineStream<LogLine>> {
        let tail = tail.to_string();
        let args = ["logs", "--follow", "--timestamps", "--tail", &tail, id];
        LineStream::spawn(self.command(args), |src, line| Some(parse::log_line(src, line, true)))
    }

    /// Pulls an Image, streaming wslc's progress lines (plain text, Docker style).
    pub fn pull(&self, reference: &str) -> Result<LineStream<LogLine>> {
        LineStream::spawn(self.command(["pull", reference]), |src, line| Some(parse::log_line(src, line, false)))
    }

    /// Opens an interactive terminal (`exec -it`) running `command` in a Container.
    #[cfg(windows)]
    pub fn exec_tty(&self, id: &str, command: &[String], rows: u16, cols: u16) -> Result<TtySession> {
        Tty::spawn(&self.exe, &exec_tty_args(id, command), rows, cols)
    }
}

pub fn exec_tty_args(id: &str, command: &[String]) -> Vec<String> {
    let mut args = vec!["exec".into(), "--interactive".into(), "--tty".into(), id.into()];
    args.extend(command.iter().cloned());
    args
}

pub fn run_args(spec: &RunSpec) -> Vec<String> {
    let mut args: Vec<String> = vec!["run".into(), "--detach".into()];
    if let Some(name) = spec.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        args.extend(["--name".into(), name.into()]);
    }
    for p in spec.ports.iter().filter(|s| !s.trim().is_empty()) {
        args.extend(["--publish".into(), p.trim().into()]);
    }
    for e in spec.env.iter().filter(|s| !s.trim().is_empty()) {
        args.extend(["--env".into(), e.trim().into()]);
    }
    for v in spec.volumes.iter().filter(|s| !s.trim().is_empty()) {
        args.extend(["--volume".into(), v.trim().into()]);
    }
    args.push(spec.image.trim().into());
    args.extend(spec.command.iter().cloned());
    args
}

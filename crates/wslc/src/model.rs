//! Domain types exposed by the adapter. Vocabulary follows GLOSSARY.md.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Version(pub u32, pub u32, pub u32, pub u32);

impl Version {
    /// Oldest WSL release whose `wslc` this app supports (first GA release).
    pub const MINIMUM: Version = Version(3, 0, 5, 0);

    pub fn parse(s: &str) -> Option<Version> {
        let mut parts = s.trim().split('.').map(|p| p.parse::<u32>().ok());
        let mut next = || parts.next().unwrap_or(Some(0));
        Some(Version(next()?, next()?, next()?, next()?))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}.{}", self.0, self.1, self.2, self.3)
    }
}

/// Whether the Default Session's VM is up. Reading it never starts the Session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Running,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerState {
    Created,
    Running,
    Paused,
    Restarting,
    Removing,
    Exited,
    Dead,
    Unknown,
}

impl ContainerState {
    pub(crate) fn parse(s: &str) -> Self {
        match s {
            "created" => Self::Created,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "restarting" => Self::Restarting,
            "removing" => Self::Removing,
            "exited" => Self::Exited,
            "dead" => Self::Dead,
            _ => Self::Unknown,
        }
    }
}

/// A Container port forwarded to the Windows host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedPort {
    pub host_ip: String,
    pub host_port: u16,
    pub container_port: u16,
    pub protocol: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    /// Full container ID.
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: ContainerState,
    /// Human status from wslc, e.g. "Up 2 seconds", "Exited (137) 1 minute ago".
    pub status: String,
    pub created_at: String,
    pub ports: Vec<PublishedPort>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    /// Short image ID.
    pub id: String,
    pub repository: String,
    pub tag: String,
    /// Human size from wslc, e.g. "7.81MB".
    pub size: String,
    pub created_since: String,
    /// Number of Containers using this Image, when wslc reports it.
    pub containers: Option<u32>,
}

impl Image {
    /// What to pass to wslc to refer to this Image: `repo:tag`, or the ID for untagged images.
    pub fn reference(&self) -> String {
        if self.repository == "<none>" || self.tag == "<none>" {
            self.id.clone()
        } else {
            format!("{}:{}", self.repository, self.tag)
        }
    }
}

/// Something changed in the Session (a container or network event from `wslc events`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    /// "container", "network", ...
    pub object: String,
    /// "create", "start", "die", "destroy", ...
    pub action: String,
    pub id: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogSource {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub source: LogSource,
    /// RFC 3339 timestamp, present when logs were requested with timestamps.
    pub timestamp: Option<String>,
    pub text: String,
}

/// What `wslc run -d` should create. Only the options the Run form offers.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSpec {
    pub image: String,
    #[serde(default)]
    pub name: Option<String>,
    /// `host:container` or `host:container/proto`.
    #[serde(default)]
    pub ports: Vec<String>,
    /// `KEY=value`.
    #[serde(default)]
    pub env: Vec<String>,
    /// `C:\host\dir:/container/path`.
    #[serde(default)]
    pub volumes: Vec<String>,
    #[serde(default)]
    pub command: Vec<String>,
}

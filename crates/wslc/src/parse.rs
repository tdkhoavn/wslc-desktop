//! Pure parsers for wslc output. wslc prints one JSON object per line and prints
//! nothing at all for an empty list, so every list parser accepts empty input.

use crate::model::*;
use crate::Error;
use serde::Deserialize;

fn json_lines<'a, T: Deserialize<'a>>(out: &'a str) -> Result<Vec<T>, Error> {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_str(l).map_err(|e| Error::Parse(format!("{e}: {l}"))))
        .collect()
}

pub fn version(out: &str) -> Result<Version, Error> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(rename = "Client")]
        client: Client,
    }
    #[derive(Deserialize)]
    struct Client {
        #[serde(rename = "Version")]
        version: String,
    }
    let raw: Raw = serde_json::from_str(out.trim()).map_err(|e| Error::Parse(e.to_string()))?;
    Version::parse(&raw.client.version)
        .ok_or_else(|| Error::Parse(format!("bad version {:?}", raw.client.version)))
}

/// Reads Session State from `wslc info --format json`, which lists the running
/// Sessions without starting any.
pub fn session_state(info: &str, session_name: &str) -> Result<SessionState, Error> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(rename = "Server")]
        server: Server,
    }
    #[derive(Deserialize)]
    struct Server {
        #[serde(rename = "Sessions", default)]
        sessions: Vec<Session>,
    }
    #[derive(Deserialize)]
    struct Session {
        #[serde(rename = "Name")]
        name: String,
    }
    let raw: Raw = serde_json::from_str(info.trim()).map_err(|e| Error::Parse(e.to_string()))?;
    let running = raw.server.sessions.iter().any(|s| s.name.eq_ignore_ascii_case(session_name));
    Ok(if running { SessionState::Running } else { SessionState::Stopped })
}

pub fn containers(out: &str) -> Result<Vec<Container>, Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Raw {
        #[serde(rename = "ID")]
        id: String,
        names: String,
        image: String,
        state: String,
        status: String,
        created_at: String,
        #[serde(default)]
        ports: String,
    }
    Ok(json_lines::<Raw>(out)?
        .into_iter()
        .map(|r| Container {
            id: r.id,
            name: r.names.split(',').next().unwrap_or_default().to_owned(),
            image: r.image,
            state: ContainerState::parse(&r.state),
            status: r.status,
            created_at: r.created_at,
            ports: published_ports(&r.ports),
        })
        .collect())
}

/// Parses wslc's port column, e.g. `127.0.0.1:18080->80/tcp, 0.0.0.0:443->443/tcp`.
/// Exposed-but-unpublished entries like `80/tcp` are skipped.
pub fn published_ports(s: &str) -> Vec<PublishedPort> {
    s.split(',')
        .filter_map(|entry| {
            let (host, container) = entry.trim().split_once("->")?;
            let (host_ip, host_port) = host.rsplit_once(':')?;
            let (container_port, protocol) = container.split_once('/').unwrap_or((container, "tcp"));
            Some(PublishedPort {
                host_ip: host_ip.trim_matches(['[', ']']).to_owned(),
                host_port: host_port.parse().ok()?,
                container_port: container_port.parse().ok()?,
                protocol: protocol.to_owned(),
            })
        })
        .collect()
}

pub fn images(out: &str) -> Result<Vec<Image>, Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Raw {
        #[serde(rename = "ID")]
        id: String,
        repository: String,
        tag: String,
        size: String,
        #[serde(default)]
        created_since: String,
        #[serde(default)]
        containers: String,
    }
    Ok(json_lines::<Raw>(out)?
        .into_iter()
        .map(|r| Image {
            id: r.id,
            repository: r.repository,
            tag: r.tag,
            size: r.size,
            created_since: r.created_since,
            containers: r.containers.parse().ok(),
        })
        .collect())
}

pub fn event(line: &str) -> Result<SessionEvent, Error> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(rename = "Type")]
        object: String,
        #[serde(rename = "Action")]
        action: String,
        #[serde(rename = "Actor")]
        actor: Actor,
    }
    #[derive(Deserialize)]
    struct Actor {
        #[serde(rename = "ID")]
        id: String,
        #[serde(rename = "Attributes", default)]
        attributes: std::collections::HashMap<String, String>,
    }
    let raw: Raw = serde_json::from_str(line.trim()).map_err(|e| Error::Parse(format!("{e}: {line}")))?;
    Ok(SessionEvent {
        object: raw.object,
        action: raw.action,
        id: raw.actor.id,
        name: raw.actor.attributes.get("name").cloned(),
    })
}

pub fn log_line(source: LogSource, line: &str, timestamps: bool) -> LogLine {
    let (timestamp, text) = match timestamps.then(|| line.split_once(' ')).flatten() {
        Some((ts, rest)) => (Some(normalize_timestamp(ts)), rest),
        None => (None, line),
    };
    LogLine { source, timestamp, text: text.to_owned() }
}

/// Pads the fraction of an RFC 3339 UTC timestamp to 9 digits
/// (`…:56.1434Z` → `…:56.143400000Z`), so timestamps compare correctly as strings.
/// Docker-style output may drop trailing zeros from the fraction.
pub fn normalize_timestamp(ts: &str) -> String {
    let Some(body) = ts.strip_suffix('Z') else { return ts.to_owned() };
    let (secs, frac) = body.split_once('.').unwrap_or((body, ""));
    if frac.len() > 9 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return ts.to_owned();
    }
    format!("{secs}.{frac:0<9}Z")
}

/// Orders Container Logs by timestamp. stdout and stderr come through separate
/// pipes, so lines from the two arrive out of order; this puts them back.
/// Stable, so lines with equal or missing timestamps keep their arrival order.
pub fn sort_log_lines(lines: &mut [LogLine]) {
    lines.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
}

/// Splits a command line typed by the user into arguments, the way a POSIX shell
/// would, without expanding anything (no variables, globs or substitutions):
/// whitespace separates arguments; `'…'` is literal; inside `"…"` a backslash
/// escapes only `$`, `` ` ``, `"`, `\` and newline; elsewhere `\x` means `x`.
/// The command runs in a Linux container, so these are the rules users expect.
pub fn split_command(line: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_arg = false; // distinguishes `""` (an empty argument) from no argument
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_arg {
                    args.push(std::mem::take(&mut cur));
                    in_arg = false;
                }
            }
            '\'' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => cur.push(c),
                        None => return Err("unterminated single quote (')".into()),
                    }
                }
            }
            '"' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('$' | '`' | '"' | '\\')) => cur.push(c),
                            Some('\n') => {}
                            Some(c) => {
                                cur.push('\\');
                                cur.push(c);
                            }
                            None => return Err("unterminated double quote (\")".into()),
                        },
                        Some(c) => cur.push(c),
                        None => return Err("unterminated double quote (\")".into()),
                    }
                }
            }
            '\\' => {
                in_arg = true;
                match chars.next() {
                    Some('\n') => {}
                    Some(c) => cur.push(c),
                    None => return Err("nothing to escape after the trailing backslash (\\)".into()),
                }
            }
            c => {
                in_arg = true;
                cur.push(c);
            }
        }
    }
    if in_arg {
        args.push(cur);
    }
    Ok(args)
}

/// Turns wslc's stderr into an error. wslc prints the message, then `Error code: WSLC_E_...`,
/// then a boilerplate "consider filing an issue" line.
pub fn command_error(stderr: &str, stdout: &str) -> Error {
    let code = stderr
        .lines()
        .find_map(|l| l.trim().strip_prefix("Error code:"))
        .map(|c| c.trim().to_owned());
    let message = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Error code:") && !l.starts_with("If this error was unexpected"))
        .collect::<Vec<_>>()
        .join("\n");
    let message = if message.is_empty() { stdout.trim().to_owned() } else { message };
    Error::Command { code, message }
}

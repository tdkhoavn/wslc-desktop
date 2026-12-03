use crate::{LogSource, Result};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

/// Lines from a long-running wslc child process (`events`, `logs -f`, `pull`).
/// Dropping the stream kills the process. `next()` returns `None` once it exits.
pub struct LineStream<T> {
    rx: mpsc::Receiver<T>,
    child: Child,
}

impl<T: Send + 'static> LineStream<T> {
    pub(crate) fn spawn<F>(mut cmd: Command, map: F) -> Result<Self>
    where
        F: Fn(LogSource, &str) -> Option<T> + Send + Sync + 'static,
    {
        let mut child = cmd.spawn()?;
        crate::job::adopt(&child);
        let (tx, rx) = mpsc::channel(256);
        let map = std::sync::Arc::new(map);
        if let Some(out) = child.stdout.take() {
            tokio::spawn(pump(out, LogSource::Stdout, tx.clone(), map.clone()));
        }
        if let Some(err) = child.stderr.take() {
            tokio::spawn(pump(err, LogSource::Stderr, tx, map));
        }
        Ok(Self { rx, child })
    }

    pub async fn next(&mut self) -> Option<T> {
        self.rx.recv().await
    }

    /// Exit code once the process has ended (call after `next()` returned `None`).
    pub async fn wait(mut self) -> Option<i32> {
        self.child.wait().await.ok().and_then(|s| s.code())
    }
}

async fn pump<R, T, F>(reader: R, source: LogSource, tx: mpsc::Sender<T>, map: std::sync::Arc<F>)
where
    R: AsyncRead + Unpin,
    F: Fn(LogSource, &str) -> Option<T>,
{
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(item) = map(source, line.trim_end_matches('\r'))
            && tx.send(item).await.is_err()
        {
            break;
        }
    }
}

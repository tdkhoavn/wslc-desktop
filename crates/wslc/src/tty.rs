//! An interactive `wslc exec -it` session inside a Windows pseudo-console (ConPTY).
//!
//! `-t` needs a real console on the Windows side: through one, `wslc` passes the
//! terminal size to the container's TTY and follows resizes. Output arrives as raw
//! bytes (VT sequences included) for a terminal emulator to render.
//!
//! On start the pseudo-console asks the terminal for its cursor position
//! (`ESC [ 6 n`) and waits for the answer. A real terminal emulator answers on
//! its own; anything else must write `ESC [ 1 ; 1 R` or nothing will happen.

use crate::{Error, Result};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// Handle to a running session: send input, resize, or end it. Cheap to share.
pub struct Tty {
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

/// What `Tty::spawn` returns: the handle, the output, and the exit code once
/// the process has ended. `output` ends after the exit code is sent.
pub struct TtySession {
    pub tty: Arc<Tty>,
    pub output: mpsc::Receiver<Vec<u8>>,
    pub exit: oneshot::Receiver<Option<u32>>,
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize { rows: rows.max(1), cols: cols.max(1), pixel_width: 0, pixel_height: 0 }
}

fn pty_error(e: impl std::fmt::Display) -> Error {
    Error::Spawn(std::io::Error::other(e.to_string()))
}

impl Tty {
    pub(crate) fn spawn(exe: &Path, args: &[String], rows: u16, cols: u16) -> Result<TtySession> {
        let pair = native_pty_system().openpty(size(rows, cols)).map_err(pty_error)?;
        let mut cmd = CommandBuilder::new(exe);
        cmd.args(args);
        let mut child = pair.slave.spawn_command(cmd).map_err(pty_error)?;
        drop(pair.slave);
        #[cfg(windows)]
        if let Some(h) = child.as_raw_handle() {
            crate::job::adopt_handle(h);
        }

        let mut reader = pair.master.try_clone_reader().map_err(pty_error)?;
        let writer = pair.master.take_writer().map_err(pty_error)?;
        let tty = Arc::new(Tty {
            killer: Mutex::new(child.clone_killer()),
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(writer),
        });

        let (out_tx, output) = mpsc::channel(64);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if out_tx.blocking_send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        // The output pipe only closes when the pseudo-console does, so close it
        // once the process has ended; closing it flushes what is left first.
        let (exit_tx, exit) = oneshot::channel();
        let waiter = tty.clone();
        std::thread::spawn(move || {
            let code = child.wait().ok().map(|s| s.exit_code());
            waiter.master.lock().unwrap().take();
            let _ = exit_tx.send(code);
        });

        Ok(TtySession { tty, output, exit })
    }

    /// Sends keyboard input (or a terminal's replies) to the process.
    pub fn write(&self, data: &[u8]) -> Result<()> {
        let mut w = self.writer.lock().unwrap();
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        match self.master.lock().unwrap().as_ref() {
            Some(m) => m.resize(size(rows, cols)).map_err(pty_error),
            None => Ok(()),
        }
    }

    /// Ends the session. The exit code still arrives on `exit`.
    pub fn kill(&self) {
        let _ = self.killer.lock().unwrap().kill();
    }
}

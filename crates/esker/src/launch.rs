//! Starting the browser and connecting to it.
//!
//! chromiumoxide's `Browser::launch` waits for the process to exit and for its stderr at the
//! same time, and when it sees the exit first it reports an empty stderr. A browser that dies on
//! start says why only there, so the handshake is done here: stderr is read before any failure
//! is reported.

use chromiumoxide::Handler;
use chromiumoxide::browser::{Browser, BrowserConfigBuilder};
use chromiumoxide::handler::HandlerConfig;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, ChildStderr};

/// How long to keep reading stderr once a launch has failed. A browser that is dying gets this
/// long to say why. It is also a bound: a live browser, or a process it started (a Chromium
/// helper, a shell's `sleep`), holds the pipe open, so there may be no end of file to wait for.
const EXIT_GRACE: Duration = Duration::from_millis(500);

/// Starts `executable` with the flags in `builder` and connects to it within `timeout`.
///
/// The `Browser` does not own the process, so `Browser::wait` does nothing: the caller waits on
/// the returned `Child`, which is killed if dropped. The error says what happened, followed by
/// whatever the browser wrote to stderr.
///
/// The handler gets `HandlerConfig::default()`, so of `builder` only the settings that shape the
/// process apply; a viewport or request timeout set on it has no effect.
pub async fn launch(
    builder: BrowserConfigBuilder,
    executable: &Path,
    timeout: Duration,
) -> Result<(Browser, Handler, Child), String> {
    let executable = resolve(executable)
        .await
        .map_err(|e| format!("{}: {e}", executable.display()))?;
    let mut child = builder
        .chrome_executable(executable)
        .build()?
        .launch()
        .map_err(|e| e.to_string())?
        .into_inner();
    let mut stderr = BufReader::new(child.stderr.take().expect("launch pipes stderr"));
    // Outside the timed future, so that what was read survives a timeout.
    let mut output = Vec::new();

    let connect = async {
        let url = devtools_url(&mut child, &mut stderr, &mut output).await?;
        Browser::connect_with_config(url, HandlerConfig::default())
            .await
            .map_err(|e| format!("cannot connect to it: {e}"))
    };
    let cause = match tokio::time::timeout(timeout, connect).await {
        Ok(Ok((browser, handler))) => return Ok((browser, handler, child)),
        Ok(Err(cause)) => cause,
        Err(_) => format!("it was not ready within {timeout:?}"),
    };
    // Before the kill, which would cut off a browser that is still writing its reason.
    let _ = tokio::time::timeout(EXIT_GRACE, stderr.read_to_end(&mut output)).await;
    // Fails only if the process has already been reaped.
    let _ = child.kill().await;
    let output = String::from_utf8_lossy(&output);
    Err(match output.trim() {
        "" => format!("{cause}; it wrote nothing to stderr"),
        text => format!("{cause}; stderr: {text}"),
    })
}

/// The absolute path to start. Links are resolved, which sandboxed browsers need, except into
/// snap, whose launcher picks the program from the name it was called by.
async fn resolve(executable: &Path) -> std::io::Result<PathBuf> {
    let canonical = tokio::fs::canonicalize(executable).await?;
    if canonical.ends_with("snap") {
        std::path::absolute(executable)
    } else {
        Ok(canonical)
    }
}

/// Collects stderr into `output` until the browser says where DevTools listens. An error means
/// it never will; the caller reads whatever it wrote that is still unread.
async fn devtools_url(
    child: &mut Child,
    stderr: &mut BufReader<ChildStderr>,
    output: &mut Vec<u8>,
) -> Result<String, String> {
    let mut line_start = 0;
    let status = loop {
        tokio::select! {
            // A read that loses the race keeps its bytes in `output`.
            read = stderr.read_until(b'\n', output) => {
                match read.map_err(|e| format!("cannot read its stderr: {e}"))? {
                    0 => break child.wait().await,
                    _ => {
                        let line = String::from_utf8_lossy(&output[line_start..]);
                        if let Some((_, url)) = line.rsplit_once("listening on ")
                            && url.starts_with("ws")
                            && url.contains("devtools/browser")
                        {
                            return Ok(url.trim().to_string());
                        }
                        line_start = output.len();
                    }
                }
            }
            status = child.wait() => break status,
        }
    };
    Err(match status {
        Ok(status) => format!("it exited during start-up ({status})"),
        Err(e) => format!("cannot wait for it: {e}"),
    })
}

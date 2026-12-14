//! Shared by the integration tests: the `esker` binary with no agent session in sight.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The built binary, printing text unless a test passes `--json`. With no terminal belay prints
/// JSON, so `ESKER_FORMAT=text` makes text the default; a flag outranks it.
pub fn esker() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_esker"));
    for name in belay_core::AGENT_MARKERS {
        command.env_remove(name);
    }
    for name in ["CLAUDE_CODE_SESSION_ID", "NO_COLOR"] {
        command.env_remove(name);
    }
    command.env("ESKER_FORMAT", "text");
    command
}

/// A browser that answers `--version` but, like Chromium in a sandbox, dies when started.
///
/// It lingers after writing its reason: chromiumoxide 0.9.1 reads stderr while it waits for the
/// exit, and reports an empty stderr when it sees the exit first. `sleep` is resolved here
/// because tests run the binary with a `PATH` that holds only fakes.
#[allow(
    dead_code,
    clippy::disallowed_methods,
    reason = "not every test binary launches a browser; there is no env adapter in test code"
)]
pub fn failing_browser(dir: &Path) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let sleep = std::env::split_paths(&path)
        .map(|d| d.join("sleep"))
        .find(|p| p.is_file())
        .expect("sleep on PATH");
    let p = dir.join("browser");
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Fake Browser 1.2'; exit 0;; esac\necho 'mach port denied' >&2\n'{}' 1\nexit 1\n",
        sleep.display()
    );
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

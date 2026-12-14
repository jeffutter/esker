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
#[allow(dead_code, reason = "not every test binary launches a browser")]
pub fn failing_browser(dir: &Path) -> PathBuf {
    browser_script(dir, "echo 'mach port denied' >&2\nexit 1")
}

/// A fake browser at `<dir>/browser` that answers `--version` and runs `launch` when started.
#[allow(dead_code, reason = "not every test binary launches a browser")]
pub fn browser_script(dir: &Path, launch: &str) -> PathBuf {
    let p = dir.join("browser");
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Fake Browser 1.2'; exit 0;; esac\n{launch}\n"
    );
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

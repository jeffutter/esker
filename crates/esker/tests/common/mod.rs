//! Shared by the integration tests: the `esker` binary with no agent session in sight.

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

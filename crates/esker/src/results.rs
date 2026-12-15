//! What a command hands to `Cli::finish`: the JSON document, the text form, how the command
//! ended, and its warnings.

use crate::check::CheckOutput;
use crate::layout::LayoutOutput;
use crate::still::StillOutput;
use belay_core::{Render, Report, Status, Style, Warning};
use serde::Serialize;

/// The `review --json` document: what `check`, `layout` and `still --sheet` each report.
#[derive(Serialize, schemars::JsonSchema)]
pub struct ReviewOutput {
    pub check: CheckOutput,
    pub layout: LayoutOutput,
    pub sheet: StillOutput,
}

/// A command's result. `value` is the `--json` document, `text` is the text form (already
/// rendered, since it needs nothing the command no longer has), `status` is `Findings` when the
/// command found problems, and `warnings` go to standard error in both formats.
pub struct Output<T: Serialize> {
    pub value: T,
    pub text: String,
    pub status: Status,
    pub warnings: Vec<Warning>,
}

impl<T: Serialize> Output<T> {
    /// A finished result without findings or warnings.
    pub fn done(value: T, text: String) -> Self {
        Self {
            value,
            text,
            status: Status::Done,
            warnings: Vec::new(),
        }
    }

    /// `Findings` when `found`, else `Done`.
    pub fn status(mut self, found: bool) -> Self {
        self.status = if found {
            Status::Findings
        } else {
            Status::Done
        };
        self
    }

    pub fn warnings(mut self, warnings: Vec<Warning>) -> Self {
        self.warnings = warnings;
        self
    }
}

impl<T: Serialize> Report for Output<T> {
    fn status(&self) -> Status {
        self.status
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

impl<T: Serialize> Render for Output<T> {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(&self.value)
    }

    fn text(&self, _: &Style) -> String {
        self.text.clone()
    }
}

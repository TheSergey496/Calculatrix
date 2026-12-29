//! History policy: record every submission (values and errors alike), keep the newest entries
//! within the configured limit, and recall inputs or results back into the buffer.
//!
//! Recalling an *input* restores editable text; recalling a *result* settles the buffer on the
//! shown value so it can be chained exactly as displayed.

use crate::buffer::InputBuffer;
use crate::evaluate::{Outcome, evaluate};
use calc_domain::Precision;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub input: String,
    pub outcome: Outcome,
}

/// Evaluate, record in history and settle the buffer on the shown result.
pub fn submit(
    buffer: &mut InputBuffer,
    history: &mut Vec<HistoryEntry>,
    limit: usize,
    precision: Precision,
) {
    if buffer.is_empty() {
        return;
    }
    let input = buffer.text().to_string();
    let outcome = evaluate(&input, precision);
    if let Outcome::Value(value) = &outcome {
        buffer.set_result(value);
    }
    history.push(HistoryEntry { input, outcome });
    if limit > 0 && history.len() > limit {
        let excess = history.len() - limit;
        history.drain(..excess);
    }
}

/// Recall a previous input into the buffer for editing.
pub fn recall(buffer: &mut InputBuffer, history: &[HistoryEntry], index: usize) {
    if let Some(entry) = history.get(index) {
        buffer.replace(&entry.input);
    }
}

/// Recall a previous result as a settled value (ready to chain).
pub fn recall_result(buffer: &mut InputBuffer, history: &[HistoryEntry], index: usize) {
    if let Some(entry) = history.get(index)
        && let Outcome::Value(value) = &entry.outcome
    {
        buffer.set_result(value);
    }
}

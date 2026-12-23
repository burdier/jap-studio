use super::ProjectDoc;
use loro::{CommitOptions, Frontiers, ID};
use std::ops::ControlFlow;

/// Persistent CRDT history entry stored in Loro's `OpLog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCommit {
    /// Encoded Loro frontier at the end of this commit (for `checkout_commit`).
    pub frontiers: Vec<u8>,
    pub message: String,
    /// Unix timestamp (seconds) stored inside the Loro commit.
    pub timestamp: i64,
    /// Number of CRDT operations contained in this commit.
    pub ops: usize,
}

// Large edits are split into multiple Loro changes carrying the same message.
// Record the last counter so only a complete edit becomes an undo target.
const EDIT_END: &str = "\u{1f}jap-end=";

impl ProjectDoc {
    /// Commits pending edits as a labeled, persistent Loro commit.
    /// If there were no actual changes to the document, Loro skips the commit without cluttering history.
    pub fn commit_change(&self, message: &str, timestamp_secs: i64) {
        let pending = self.doc.get_pending_txn_len();
        let labeled;
        // Loro can coalesce adjacent changes with the same label. A reorder is
        // often just one move operation. Give it its own undo boundary too.
        let message = if pending > 0
            && !message.trim().is_empty()
            && let Some(end) = self.doc.oplog_vv().get_last(self.doc.peer_id())
        {
            // The version vector already includes this peer's pending operations.
            labeled = format!("{message}{EDIT_END}{end}");
            labeled.as_str()
        } else {
            message
        };
        self.doc.commit_with(
            CommitOptions::new()
                .commit_msg(message)
                .timestamp(timestamp_secs),
        );
    }

    /// Returns the encoded current Loro frontier after committing pending changes.
    pub fn latest_frontiers(&self) -> Vec<u8> {
        self.doc.commit();
        self.doc.oplog_frontiers().encode()
    }

    /// Walks Loro's `OpLog` and returns chronological history (from oldest to latest).
    /// Preserves messages and timestamps persisted inside the `.loro` file.
    pub fn history_commits(&self, limit: usize) -> Vec<ProjectCommit> {
        self.doc.commit();
        let tip = self.doc.oplog_frontiers();
        if tip.is_empty() {
            return Vec::new();
        }
        let mut raw = Vec::new();
        let tip_ids = tip.to_vec();
        let _ = self.doc.travel_change_ancestors(&tip_ids, &mut |meta| {
            if meta.len == 0 {
                return ControlFlow::Continue(());
            }
            let end_counter = meta.id.counter + (meta.len as i32) - 1;
            let end_id = ID::new(meta.id.peer, end_counter);
            let frontiers = Frontiers::from(end_id).encode();
            let mut label = meta.message.as_deref();
            if let Some((text, counter)) = label.and_then(|s| s.rsplit_once(EDIT_END))
                && let Ok(end) = counter.parse::<i32>()
            {
                if end_counter < end {
                    return ControlFlow::Continue(());
                }
                label = Some(text);
            }
            let message = label
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            raw.push((frontiers, message, meta.timestamp, meta.len));
            if raw.len() >= limit.saturating_mul(2).max(64) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });

        // Filter to labeled commits only when the project already uses commit messages;
        // for older `.loro` files without messages, expose the latest valid state.
        let has_labeled = raw.iter().any(|(_, msg, _, _)| msg.is_some());
        let mut commits: Vec<ProjectCommit> = if has_labeled {
            raw.into_iter()
                .filter_map(|(frontiers, msg, timestamp, ops)| {
                    msg.map(|message| ProjectCommit {
                        frontiers,
                        message,
                        timestamp,
                        ops,
                    })
                })
                .take(limit)
                .collect()
        } else {
            raw.into_iter()
                .take(1)
                .map(|(frontiers, _, timestamp, ops)| ProjectCommit {
                    frontiers,
                    message: "Saved state".into(),
                    timestamp,
                    ops,
                })
                .collect()
        };
        // `travel_change_ancestors` walks newest-to-oldest; reverse to chronological order.
        commits.reverse();
        commits
    }

    /// Loro time-travel: creates an isolated view of the document at the given frontier
    /// without altering or truncating the full history.
    pub fn checkout_commit(&self, frontiers: &[u8]) -> Result<Self, String> {
        let decoded =
            Frontiers::decode(frontiers).map_err(|e| format!("Invalid Loro frontier: {e}"))?;
        let forked = self
            .doc
            .fork_at(&decoded)
            .map_err(|e| format!("Loro checkout failed: {e}"))?;
        let project = Self { doc: forked };
        project.validate()?;
        Ok(project)
    }
}

//! Ordinal-driven bulk status marking ("batch").
//!
//! This is deliberately a separate, much simpler path than the matcher-based
//! manager protocol. The web UI decides discard/lock per scan ordinal; this
//! module trusts that sequence and walks to each absolute position, applying
//! only cheap safety checks instead of the manager's full-object equality and
//! per-item full-rescan fallback (which never matched under the redesigned UI).
//!
//! The wire format is the `sequence.json` the web评分 step produces, kept
//! snake_case so the file can be POSTed as-is:
//!
//! ```json
//! {"count":2982,"actions":[
//!   {"uid":1,"action":"skip","equipped":true,"set_id":"110","slot":"Body",
//!    "level":15,"mainstat":"CRIT Rate","location":"8010"}
//! ]}
//! ```

use serde::{Deserialize, Serialize};

use crate::error::{HsrError, HsrResult};

/// One ordinal-indexed decision. `uid` is 1-based scan order (the `_uid` of the
/// export); the scanner converts it to a 0-based ordinal.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct BatchAction {
    pub uid: usize,
    /// `discard` | `lock` | `skip`. Unknown values are treated as `skip`.
    pub action: String,
    pub equipped: bool,
    pub set_id: String,
    pub slot: String,
    pub level: u8,
    /// Visible main-stat display name, e.g. `CRIT Rate`.
    pub mainstat: String,
    /// Non-empty means the game reports the piece as equipped.
    pub location: Option<String>,
}

impl Default for BatchAction {
    fn default() -> Self {
        Self {
            uid: 0,
            action: "skip".to_owned(),
            equipped: false,
            set_id: String::new(),
            slot: String::new(),
            level: 0,
            mainstat: String::new(),
            location: None,
        }
    }
}

impl BatchAction {
    pub fn kind(&self) -> BatchActionKind {
        match self.action.as_str() {
            "discard" => BatchActionKind::Discard,
            "lock" => BatchActionKind::Lock,
            _ => BatchActionKind::Skip,
        }
    }

    /// A piece is protected when the web step marked it skip, reported it
    /// equipped, or carries a non-empty location.
    pub fn is_protected(&self) -> bool {
        self.kind() == BatchActionKind::Skip
            || self.equipped
            || self
                .location
                .as_deref()
                .is_some_and(|location| !location.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchActionKind {
    Discard,
    Lock,
    Skip,
}

/// Whole-sequence request. Extra fields present in `sequence.json`
/// (`reason`, `lock_now`, `discard_now`, ...) are ignored on purpose.
#[derive(Clone, Debug, Deserialize)]
pub struct BatchRequest {
    /// Total relic count observed at scan time; must equal the fresh scan.
    pub count: usize,
    pub actions: Vec<BatchAction>,
}

impl BatchRequest {
    pub fn parse_json(input: &str) -> HsrResult<Self> {
        let request: Self = serde_json::from_str(input).map_err(|error| {
            HsrError::new(
                "HSR-BATCH-JSON-INVALID",
                crate::error::hints::JSON_INVALID,
                format!("batch JSON parse failed at line {} column {}", error.line(), error.column()),
            )
        })?;
        request.validate()?;
        Ok(request)
    }

    pub fn validate(&self) -> HsrResult<()> {
        if self.count == 0 {
            return Err(HsrError::new(
                "HSR-BATCH-COUNT-INVALID",
                crate::error::hints::SCREEN_INVALID,
                "batch count must be greater than zero",
            ));
        }
        if self.actions.is_empty() {
            return Err(HsrError::new(
                "HSR-BATCH-ACTIONS-EMPTY",
                crate::error::hints::SCREEN_INVALID,
                "batch actions must not be empty",
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for action in &self.actions {
            if action.uid == 0 || action.uid > self.count {
                return Err(HsrError::new(
                    "HSR-BATCH-UID-RANGE",
                    crate::error::hints::SCREEN_INVALID,
                    format!("batch uid {} outside 1..={}", action.uid, self.count),
                ));
            }
            if !seen.insert(action.uid) {
                return Err(HsrError::new(
                    "HSR-BATCH-UID-DUPLICATE",
                    crate::error::hints::SCREEN_INVALID,
                    format!("batch uid {} appears more than once", action.uid),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BatchResult {
    pub verified_discard: usize,
    pub verified_lock: usize,
    pub skipped: usize,
    /// Number of periodic ordinal spot-checks performed.
    pub checked: usize,
    /// Number of per-item click/verify failures plus any stop-causing drift.
    pub errors: usize,
    /// True when execution stopped early (position drift, spot-check drift, cancel).
    pub stopped: bool,
    /// Why execution stopped early; empty on a clean full run.
    pub stop_reason: String,
    /// Bounded diagnostic messages for the errors above.
    pub details: Vec<String>,
}

/// Saved progress for resumable batch execution. Written after every applied
/// card; on a new request with the same sequence key, execution resumes after
/// `last_uid` instead of starting over from uid 1.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BatchProgress {
    pub sequence_key: String,
    pub last_uid: usize,
    pub verified_discard: usize,
    pub verified_lock: usize,
    pub skipped: usize,
    pub checked: usize,
}

impl BatchRequest {
    /// Stable fingerprint of the sequence content, used to decide whether a
    /// saved progress record belongs to this exact request.
    pub fn sequence_key(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(self.count.to_le_bytes());
        for a in &self.actions {
            h.update(a.uid.to_le_bytes());
            h.update([0u8]);
            h.update(a.action.as_bytes());
            h.update([0u8]);
            h.update(a.set_id.as_bytes());
            h.update([0u8]);
            h.update([a.level]);
            h.update(a.mainstat.as_bytes());
            h.update([0u8]);
        }
        let digest = h.finalize();
        digest.iter().map(|b| format!("{:02x}", b)).collect()
    }
}

/// Load a saved progress record; any error is treated as "no progress".
pub fn load_progress(path: &std::path::Path) -> Option<BatchProgress> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<BatchProgress>(&text).ok()
}

/// Persist progress atomically (write temp + rename) so a crash mid-write
/// cannot leave a corrupt record that would be mistaken for progress.
pub fn save_progress(path: &std::path::Path, progress: &BatchProgress) {
    if let Ok(text) = serde_json::to_string(progress) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, &text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(uid: usize, kind: &str, equipped: bool, location: &str) -> BatchAction {
        BatchAction {
            uid,
            action: kind.to_owned(),
            equipped,
            location: if location.is_empty() { None } else { Some(location.to_owned()) },
            ..Default::default()
        }
    }

    #[test]
    fn kind_and_protection_rules() {
        assert_eq!(action(1, "discard", false, "").kind(), BatchActionKind::Discard);
        assert_eq!(action(1, "lock", false, "").kind(), BatchActionKind::Lock);
        assert_eq!(action(1, "skip", false, "").kind(), BatchActionKind::Skip);
        assert_eq!(action(1, "???", false, "").kind(), BatchActionKind::Skip);
        assert!(action(1, "discard", false, "").is_protected() == false);
        assert!(action(1, "discard", true, "").is_protected());
        assert!(action(1, "discard", false, "8010").is_protected());
        assert!(action(1, "skip", false, "").is_protected());
    }

    #[test]
    fn parses_sequence_shape_and_rejects_bad_uid() {
        let json = r#"{"count":2,"actions":[
            {"uid":1,"action":"skip","reason":"equipped","set_id":"110","slot":"Body",
             "level":15,"equipped":true,"lock_now":true,"discard_now":false,"mainstat":"CRIT Rate","location":"8010"},
            {"uid":2,"action":"discard","set_id":"329","slot":"Link Rope","level":15,
             "equipped":false,"lock_now":false,"discard_now":false,"mainstat":"ATK","location":""}
        ]}"#;
        let request = BatchRequest::parse_json(json).unwrap();
        assert_eq!(request.count, 2);
        assert_eq!(request.actions.len(), 2);
        assert!(request.actions[0].is_protected());
        assert_eq!(request.actions[1].kind(), BatchActionKind::Discard);
        assert_eq!(request.actions[1].mainstat, "ATK");

        let bad = r#"{"count":2,"actions":[{"uid":3,"action":"lock"}]}"#;
        assert!(BatchRequest::parse_json(bad).is_err());
        let dup = r#"{"count":2,"actions":[{"uid":1,"action":"lock"},{"uid":1,"action":"lock"}]}"#;
        assert!(BatchRequest::parse_json(dup).is_err());
    }
}

//! The signup step outcome shared by provisioning and removal, and the upstream failure classifier:
//! transport, 5xx, 408 and 429 retry; any other status is a refusal, with the message capped at 400
//! characters.

use serde_json::Value;

use crate::signup::upstream::UpstreamError;

/// The outcome of one signup step.
pub(super) enum Outcome {
    Ok(Value),
    /// Nothing to do, and that is not a failure (recorded `skipped` with its code; the chain goes on).
    Skip(&'static str, String, Value),
    Retry(&'static str, String),
    Fail(&'static str, String),
    /// A guard refused: nothing was touched by this step; an operator looks before Retry.
    Block(&'static str, String),
}

impl Outcome {
    pub(super) fn landed(&self) -> bool {
        matches!(self, Outcome::Ok(_) | Outcome::Skip(..))
    }
}

/// An upstream failure as a step outcome: transport, 5xx, 408 and 429 retry; any other status is a
/// refusal.
pub(super) fn upstream(code: &'static str, e: &UpstreamError) -> Outcome {
    let msg: String = e.message.chars().take(400).collect();
    match e.status {
        None => Outcome::Retry(code, msg),
        Some(s) if s >= 500 || s == 408 || s == 429 => Outcome::Retry(code, msg),
        Some(_) => Outcome::Fail(code, msg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_failures_classify_by_status() {
        let retry = |s: Option<u16>| {
            matches!(
                upstream("x", &UpstreamError::new(s, "m")),
                Outcome::Retry(..)
            )
        };
        // Transport failures and transient statuses retry.
        assert!(retry(None));
        assert!(retry(Some(502)));
        assert!(retry(Some(503)));
        assert!(retry(Some(429)));
        assert!(retry(Some(408)));
        // Other statuses are refusals.
        assert!(!retry(Some(400)));
        assert!(!retry(Some(403)));
        assert!(!retry(Some(409)));
    }
}

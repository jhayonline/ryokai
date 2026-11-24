//! What a cert-manager Certificate's status says, in the three states a customer sees.
//!
//! Separated from the reading so the rule can be tested without a cluster.

use serde_json::Value;

/// Where a custom hostname's certificate has got to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Issuing,
    Issued,
    /// With cert-manager's own reason, which names what went wrong.
    Failed(String),
}

impl State {
    /// The `certificate_status` value, and the reason to record with a failure.
    #[must_use]
    pub fn as_column(&self) -> (String, Option<String>) {
        match self {
            Self::Issuing => ("issuing".to_owned(), None),
            Self::Issued => ("issued".to_owned(), None),
            Self::Failed(reason) => ("failed".to_owned(), Some(reason.clone())),
        }
    }
}

fn condition<'a>(status: &'a Value, kind: &str) -> Option<&'a Value> {
    status["conditions"]
        .as_array()?
        .iter()
        .find(|condition| condition["type"] == kind)
}

/// Reads a Certificate's `status`.
///
/// `Ready=True` is issued. An `Issuing` condition that is `False` with reason
/// `Failed` is a failure, and cert-manager retries it on its own backoff, so it is
/// reported rather than acted on. Anything else, including no status yet, is still
/// issuing.
#[must_use]
pub fn state(status: Option<&Value>) -> State {
    let Some(status) = status else {
        return State::Issuing;
    };
    if condition(status, "Ready").is_some_and(|ready| ready["status"] == "True") {
        return State::Issued;
    }
    if let Some(issuing) = condition(status, "Issuing")
        && issuing["status"] == "False"
        && issuing["reason"] == "Failed"
    {
        let message = issuing["message"]
            .as_str()
            .unwrap_or("The certificate authority refused the request.");
        let reason: String = format!("The certificate could not be issued: {message}")
            .chars()
            .take(500)
            .collect();
        return State::Failed(reason);
    }
    State::Issuing
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ready_is_issued() {
        let status = json!({ "conditions": [{ "type": "Ready", "status": "True" }] });
        assert_eq!(state(Some(&status)), State::Issued);
    }

    #[test]
    fn nothing_yet_is_still_issuing() {
        assert_eq!(state(None), State::Issuing);
        let status = json!({ "conditions": [
            { "type": "Ready", "status": "False", "reason": "DoesNotExist" },
            { "type": "Issuing", "status": "True" }
        ] });
        assert_eq!(state(Some(&status)), State::Issuing);
    }

    #[test]
    fn a_failed_issuance_carries_its_reason() {
        let status = json!({ "conditions": [
            { "type": "Ready", "status": "False" },
            { "type": "Issuing", "status": "False", "reason": "Failed",
              "message": "DNS problem: NXDOMAIN looking up A for shop.example.com" }
        ] });
        let State::Failed(reason) = state(Some(&status)) else {
            panic!("expected a failure");
        };
        assert!(reason.contains("NXDOMAIN"), "{reason}");
    }
}

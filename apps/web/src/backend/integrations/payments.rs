//! The payment provider: Paystack when `PAYSTACK_SECRET_KEY` is set, otherwise a
//! sandbox that behaves the same way without taking money.
//!
//! Chosen once at startup, so a deployment is never half on one and half on the
//! other, and the webhook verifies against the same secret a charge was started
//! with. Everything downstream works on one flattened [`Delivery`]: the treasury
//! never learns which provider sent it. See docs/PAYMENTS.md.
//!
//! The provider only ever starts a payment and reports it. Crediting is the
//! treasury's, after the delivery has been recorded, so a request handler here can
//! never put money in a wallet even if something in it were wrong.

use std::time::Duration;

use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::{Sha256, Sha512};

/// The channels a customer can pay through, as `payment_channel` names them.
pub const CHANNELS: [(&str, &str); 4] = [
    ("mtn_momo", "MTN Mobile Money"),
    ("telecel_cash", "Telecel Cash"),
    ("at_money", "AT Money"),
    ("card", "Card"),
];

/// The smallest top-up, in pesewas: below it the provider's fee is most of it.
pub const MINIMUM_PESEWAS: i64 = 500;
/// The largest single top-up, in pesewas.
pub const MAXIMUM_PESEWAS: i64 = 1_000_000;

#[derive(Clone)]
pub enum Provider {
    /// Paystack, with the account's secret key.
    Paystack { secret: String },
    /// No money moves. Signs deliveries the way Paystack does, so the webhook's
    /// signature check is exercised rather than stubbed.
    Sandbox { secret: String },
}

impl std::fmt::Debug for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// What starting a payment returns: where to send the customer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub authorization_url: String,
}

/// One verified report from the provider, flattened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub delivery_id: String,
    pub event_name: String,
    pub reference: String,
    /// The provider's own word for the outcome: `success`, `failed`, `abandoned`.
    pub status: String,
    pub amount_pesewas: i64,
    pub fee_pesewas: i64,
    pub channel: String,
    /// The last digits of the paying number or card, never the whole of either.
    pub account_hint: Option<String>,
    pub payload: Value,
}

/// What a customer asked to pay.
#[derive(Clone, Debug)]
pub struct Charge<'a> {
    pub reference: &'a str,
    pub amount_pesewas: i64,
    pub channel: &'a str,
    pub email: &'a str,
    /// Where the provider sends the customer back to.
    pub return_url: &'a str,
}

impl Provider {
    /// Paystack if its key is set, else the sandbox if its secret is, else none.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        if let Some(secret) = var("PAYSTACK_SECRET_KEY") {
            return Some(Self::Paystack { secret });
        }
        var("PAYMENTS_SANDBOX_SECRET").map(|secret| Self::Sandbox { secret })
    }

    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Paystack { .. } => "paystack",
            Self::Sandbox { .. } => "sandbox",
        }
    }

    #[must_use]
    pub const fn is_sandbox(&self) -> bool {
        matches!(self, Self::Sandbox { .. })
    }

    /// Starts a payment and says where to send the customer to finish it.
    ///
    /// # Errors
    ///
    /// Returns a message for the customer when the provider refused or could not be
    /// reached.
    pub async fn start(&self, charge: &Charge<'_>) -> Result<Started, String> {
        match self {
            Self::Sandbox { .. } => Ok(Started {
                authorization_url: format!(
                    "{}?sandbox_reference={}",
                    charge.return_url, charge.reference
                ),
            }),
            Self::Paystack { secret } => {
                // Paystack's hosted checkout takes the phone prompt or the card
                // itself, so no card form is ever rendered here. Restricting the
                // channel keeps the customer on the one they chose.
                let channel = if charge.channel == "card" {
                    "card"
                } else {
                    "mobile_money"
                };
                let response = reqwest::Client::builder()
                    .timeout(Duration::from_secs(15))
                    .build()
                    .map_err(|_| "Payments are unavailable right now.".to_owned())?
                    .post("https://api.paystack.co/transaction/initialize")
                    .bearer_auth(secret)
                    .json(&json!({
                        "email": charge.email,
                        "amount": charge.amount_pesewas,
                        "currency": "GHS",
                        "reference": charge.reference,
                        "channels": [channel],
                        "callback_url": charge.return_url,
                    }))
                    .send()
                    .await
                    .map_err(|_| {
                        "Paystack could not be reached. Try again in a moment.".to_owned()
                    })?;
                let body: Value = response
                    .json()
                    .await
                    .map_err(|_| "Paystack answered with something unreadable.".to_owned())?;
                match body["data"]["authorization_url"].as_str() {
                    Some(url) if body["status"] == true => Ok(Started {
                        authorization_url: url.to_owned(),
                    }),
                    _ => Err(format!(
                        "Paystack refused the payment: {}",
                        body["message"].as_str().unwrap_or("no reason given")
                    )),
                }
            }
        }
    }

    /// Whether `signature` is this provider's signature over exactly `body`.
    #[must_use]
    pub fn verify(&self, body: &[u8], signature: Option<&str>) -> bool {
        let Some(Ok(presented)) = signature.map(hex::decode) else {
            return false;
        };
        match self {
            Self::Paystack { secret } => Hmac::<Sha512>::new_from_slice(secret.as_bytes())
                .map(|mut mac| {
                    mac.update(body);
                    mac.verify_slice(&presented).is_ok()
                })
                .unwrap_or(false),
            Self::Sandbox { secret } => Hmac::<Sha256>::new_from_slice(secret.as_bytes())
                .map(|mut mac| {
                    mac.update(body);
                    mac.verify_slice(&presented).is_ok()
                })
                .unwrap_or(false),
        }
    }

    /// The header the signature arrives in.
    #[must_use]
    pub const fn signature_header(&self) -> &'static str {
        match self {
            Self::Paystack { .. } => "x-paystack-signature",
            Self::Sandbox { .. } => "x-ryokai-signature",
        }
    }

    /// Signs a body as the sandbox provider would. Only the sandbox can.
    #[must_use]
    pub fn sandbox_sign(&self, body: &[u8]) -> Option<String> {
        let Self::Sandbox { secret } = self else {
            return None;
        };
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
        mac.update(body);
        Some(hex::encode(mac.finalize().into_bytes()))
    }
}

/// Reads a delivery's body. `None` for an event that is not about a charge.
#[must_use]
pub fn parse(body: &[u8]) -> Option<Delivery> {
    let payload: Value = serde_json::from_slice(body).ok()?;
    let event = payload["event"].as_str()?.to_owned();
    if !event.starts_with("charge.") {
        return None;
    }
    let data = &payload["data"];
    let reference = data["reference"].as_str()?.to_owned();
    let delivery_id = match payload["id"].as_str() {
        Some(id) => id.to_owned(),
        // Paystack sends no delivery id; the transaction id and the event together
        // name one delivery, which is what makes a retried one a duplicate.
        None => format!("{}:{}", data["id"].as_i64().unwrap_or_default(), event),
    };
    let hint = data["account"]
        .as_str()
        .or_else(|| data["authorization"]["last4"].as_str())
        .map(|digits| {
            let digits: String = digits.chars().filter(char::is_ascii_digit).collect();
            digits[digits.len().saturating_sub(4)..].to_owned()
        })
        .filter(|digits| !digits.is_empty());
    Some(Delivery {
        delivery_id,
        event_name: event,
        reference,
        status: data["status"].as_str().unwrap_or("unknown").to_owned(),
        amount_pesewas: data["amount"].as_i64().unwrap_or_default(),
        fee_pesewas: data["fees"].as_i64().unwrap_or_default(),
        channel: data["channel"].as_str().unwrap_or_default().to_owned(),
        account_hint: hint,
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox() -> Provider {
        Provider::Sandbox {
            secret: "sandbox-secret".to_owned(),
        }
    }

    #[test]
    fn a_signed_body_verifies_and_a_changed_byte_does_not() {
        let body = br#"{"event":"charge.success","data":{"reference":"r","amount":1000}}"#;
        let provider = sandbox();
        let signature = provider.sandbox_sign(body);
        assert!(provider.verify(body, signature.as_deref()));

        // The attack this exists to stop: a genuine delivery replayed with the amount raised.
        let raised = br#"{"event":"charge.success","data":{"reference":"r","amount":9000}}"#;
        assert!(!provider.verify(raised, signature.as_deref()));
        assert!(!provider.verify(body, None));
        assert!(!provider.verify(body, Some("not hex")));
    }

    #[test]
    fn paystack_signs_with_sha512_of_its_secret() {
        let provider = Provider::Paystack {
            secret: "sk_test_x".to_owned(),
        };
        let body = b"{}";
        let mut mac =
            Hmac::<Sha512>::new_from_slice(b"sk_test_x").unwrap_or_else(|_| unreachable!());
        mac.update(body);
        let signature = hex::encode(mac.finalize().into_bytes());
        assert!(provider.verify(body, Some(&signature)));
        assert!(
            provider.sandbox_sign(body).is_none(),
            "only the sandbox signs"
        );
    }

    #[test]
    fn a_delivery_flattens_and_keeps_only_the_last_digits() {
        let body = br#"{"id":"dlv-1","event":"charge.success","data":{"reference":"rk_1","status":"success","amount":5000,"fees":95,"channel":"mobile_money","account":"0241234567"}}"#;
        let delivery = parse(body).unwrap_or_else(|| unreachable!());
        assert_eq!(delivery.reference, "rk_1");
        assert_eq!(delivery.amount_pesewas, 5000);
        assert_eq!(delivery.fee_pesewas, 95);
        assert_eq!(delivery.account_hint.as_deref(), Some("4567"));
        assert_eq!(delivery.delivery_id, "dlv-1");

        // Paystack's shape: no delivery id, the card's last four under authorization.
        let paystack = br#"{"event":"charge.success","data":{"id":42,"reference":"rk_2","status":"success","amount":100,"authorization":{"last4":"4081"}}}"#;
        let delivery = parse(paystack).unwrap_or_else(|| unreachable!());
        assert_eq!(delivery.delivery_id, "42:charge.success");
        assert_eq!(delivery.account_hint.as_deref(), Some("4081"));

        assert!(parse(br#"{"event":"transfer.success","data":{}}"#).is_none());
    }
}

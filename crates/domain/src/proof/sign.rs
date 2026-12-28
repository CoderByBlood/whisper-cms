//! Making a right proof: for test files and tests, which stand in for the service that sends.

use std::fmt::Write as _;

use base64ct::{Base64, Encoding as _};
use hmac::Mac as _;
use jiff::Timestamp;

use super::{Form, ProofKey, ProofKind};

impl ProofKey {
    /// The headers, by their names, with which a service that has this secret sends `message` at
    /// `moment`. `id` is that of the message, which only [`Form::StandardWebhooks`] has.
    ///
    /// ```
    /// use domain::proof::{Form, ProofKey, ProofKind};
    /// use domain::secrets::SecretValue;
    /// use jiff::Timestamp;
    ///
    /// let secret = SecretValue::new(b"It's a Secret to Everybody".to_vec())?;
    /// let key = ProofKey::new(&ProofKind::Signature(Form::Github), &secret)?;
    /// let headers = key.sign(b"Hello, World!", "m_1", Timestamp::UNIX_EPOCH);
    /// assert_eq!(headers[0].0, "x-hub-signature-256");
    /// assert!(headers[0].1.starts_with("sha256=757107ea"));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn sign(&self, message: &[u8], id: &str, moment: Timestamp) -> Vec<(String, String)> {
        let time = moment.as_second().to_string();
        let signed = |before: &[&str]| {
            let mut signing = self.signing.clone();
            for part in before {
                signing.update(part.as_bytes());
            }
            signing.chain_update(message).finalize().into_bytes()
        };
        let hex = |before: &[&str]| {
            signed(before).iter().fold(String::new(), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");
                hex
            })
        };
        let base64 = |before: &[&str]| Base64::encode_string(&signed(before));
        let headers = match &self.by {
            ProofKind::Signature(Form::Github) => {
                vec![("x-hub-signature-256", format!("sha256={}", hex(&[])))]
            }
            ProofKind::Signature(Form::Forgejo) => vec![("x-forgejo-signature", hex(&[]))],
            ProofKind::Signature(Form::Shopify) => vec![("x-shopify-hmac-sha256", base64(&[]))],
            ProofKind::Signature(Form::Stripe) => {
                let signature = hex(&[&time, "."]);
                vec![("stripe-signature", format!("t={time},v1={signature}"))]
            }
            ProofKind::Signature(Form::Slack) => {
                let signature = hex(&["v0:", &time, ":"]);
                vec![
                    ("x-slack-signature", format!("v0={signature}")),
                    ("x-slack-request-timestamp", time),
                ]
            }
            ProofKind::Signature(Form::StandardWebhooks) => {
                let signature = base64(&[id, ".", &time, "."]);
                vec![
                    ("webhook-id", id.to_owned()),
                    ("webhook-signature", format!("v1,{signature}")),
                    ("webhook-timestamp", time),
                ]
            }
            ProofKind::Token(header) => {
                // A token is ASCII.
                let token = String::from_utf8_lossy(&self.secret);
                let header = header.as_str();
                let before = if header == "authorization" {
                    "Bearer "
                } else {
                    ""
                };
                vec![(header, format!("{before}{token}"))]
            }
        };
        let named = |(name, value): (&str, String)| (name.to_owned(), value);
        headers.into_iter().map(named).collect()
    }
}

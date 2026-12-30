//! WhatsApp Business Platform connector (official Graph API) plus webhook
//! verification helpers for inbound messages.

use std::sync::Arc;

use async_trait::async_trait;
use kaal_core::{HttpTransport, KaalError, Result};
use kaal_security::{SecretString, crypto};
use serde_json::{Value, json};

use crate::{ActionSpec, ApiClient, Connector, IntegrationConfig, IntegrationKind};

pub struct WhatsAppConnector {
    api: ApiClient,
    name: String,
    phone_number_id: String,
    waba_id: Option<String>,
    access_token: SecretString,
    verify_token: Option<String>,
    app_secret: Option<String>,
}

impl WhatsAppConnector {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        config: &IntegrationConfig,
        access_token: SecretString,
    ) -> Result<Self> {
        let base = config
            .setting("base_url")
            .unwrap_or("https://graph.facebook.com/v21.0")
            .to_string();
        Ok(Self {
            api: ApiClient::new(http, base),
            name: config.name.clone(),
            phone_number_id: config.require_setting("phone_number_id")?,
            waba_id: config.setting("waba_id").map(str::to_string),
            access_token,
            verify_token: config.setting("verify_token").map(str::to_string),
            app_secret: config.setting("app_secret").map(str::to_string),
        })
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![(
            "authorization".into(),
            format!("Bearer {}", self.access_token.expose()),
        )]
    }

    /// Meta's GET verification handshake.
    pub fn verify_subscription(&self, mode: &str, token: &str, challenge: &str) -> Result<String> {
        if mode != "subscribe" {
            return Err(KaalError::Auth("unexpected hub.mode".into()));
        }
        match &self.verify_token {
            Some(expected) if crypto::constant_time_eq(expected.as_bytes(), token.as_bytes()) => {
                Ok(challenge.to_string())
            }
            Some(_) => Err(KaalError::Auth("webhook verify token mismatch".into())),
            None => Err(KaalError::Config(
                "set `verify_token` in the WhatsApp integration settings".into(),
            )),
        }
    }

    /// Constant-time HMAC check of `X-Hub-Signature-256`.
    pub fn verify_signature(&self, body: &[u8], signature_header: &str) -> Result<()> {
        let secret = self.app_secret.as_ref().ok_or_else(|| {
            KaalError::Config("set `app_secret` to verify WhatsApp webhooks".into())
        })?;
        let expected = crypto::hmac_sha256_hex(secret, body);
        let provided = signature_header
            .strip_prefix("sha256=")
            .unwrap_or(signature_header);
        if crypto::constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
            Ok(())
        } else {
            Err(KaalError::Auth("invalid WhatsApp webhook signature".into()))
        }
    }
}

#[async_trait]
impl Connector for WhatsAppConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::WhatsApp
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "send_text",
                description: "Send a WhatsApp text message.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "to": {"type": "string", "description": "E.164 number, digits only"},
                        "body": {"type": "string"}
                    },
                    "required": ["to", "body"]
                }),
                write: true,
            },
            ActionSpec {
                name: "list_templates",
                description: "List approved message templates.",
                input_schema: json!({"type": "object", "properties": {}}),
                write: false,
            },
            ActionSpec {
                name: "mark_read",
                description: "Mark an inbound message as read.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"message_id": {"type": "string"}},
                    "required": ["message_id"]
                }),
                write: true,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let value = self
            .api
            .get(
                &format!(
                    "/{}?fields=display_phone_number,verified_name",
                    self.phone_number_id
                ),
                &self.headers(),
            )
            .await?;
        Ok(format!(
            "connected to {} ({})",
            value
                .get("verified_name")
                .and_then(|v| v.as_str())
                .unwrap_or("WhatsApp Business"),
            value
                .get("display_phone_number")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown number")
        ))
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        match action {
            "send_text" => {
                let to = args
                    .get("to")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("to is required".into()))?;
                let body = args
                    .get("body")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("body is required".into()))?;
                self.api
                    .send_json(
                        "POST",
                        &format!("/{}/messages", self.phone_number_id),
                        json!({
                            "messaging_product": "whatsapp",
                            "recipient_type": "individual",
                            "to": to,
                            "type": "text",
                            "text": {"preview_url": false, "body": body}
                        }),
                        &self.headers(),
                    )
                    .await
            }
            "list_templates" => {
                let waba = self
                    .waba_id
                    .as_ref()
                    .ok_or_else(|| KaalError::Config("set `waba_id` to list templates".into()))?;
                self.api
                    .get(
                        &format!("/{waba}/message_templates?limit=50"),
                        &self.headers(),
                    )
                    .await
            }
            "mark_read" => {
                let id = args
                    .get("message_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("message_id is required".into()))?;
                self.api
                    .send_json(
                        "POST",
                        &format!("/{}/messages", self.phone_number_id),
                        json!({
                            "messaging_product": "whatsapp",
                            "status": "read",
                            "message_id": id
                        }),
                        &self.headers(),
                    )
                    .await
            }
            other => Err(KaalError::NotFound(format!(
                "WhatsApp action `{other}` is not implemented"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    fn config() -> IntegrationConfig {
        let mut config = IntegrationConfig::new(IntegrationKind::WhatsApp, "WhatsApp");
        config
            .settings
            .insert("phone_number_id".into(), "1234".into());
        config.settings.insert("waba_id".into(), "999".into());
        config
            .settings
            .insert("verify_token".into(), "verify-me".into());
        config
            .settings
            .insert("app_secret".into(), "appsecret".into());
        config
    }

    #[tokio::test]
    async fn sends_text_messages() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({
            "messages": [{"id": "wamid.1"}]
        }))]);
        let connector =
            WhatsAppConnector::new(transport.clone(), &config(), SecretString::new("token"))
                .unwrap();
        let result = connector
            .execute("send_text", json!({"to": "15551234567", "body": "Hello"}))
            .await
            .unwrap();
        assert_eq!(result["messages"][0]["id"], "wamid.1");
        let request = transport.last_request().unwrap();
        assert!(request.url.ends_with("/1234/messages"));
        let body = transport.last_body().unwrap();
        assert_eq!(body["type"], "text");
        assert_eq!(body["text"]["body"], "Hello");
    }

    #[test]
    fn verifies_webhook_subscription() {
        let connector = WhatsAppConnector::new(
            MockTransport::new(vec![]),
            &config(),
            SecretString::new("token"),
        )
        .unwrap();
        assert_eq!(
            connector
                .verify_subscription("subscribe", "verify-me", "challenge-1")
                .unwrap(),
            "challenge-1"
        );
        assert!(
            connector
                .verify_subscription("subscribe", "wrong", "x")
                .is_err()
        );
        assert!(
            connector
                .verify_subscription("unsubscribe", "verify-me", "x")
                .is_err()
        );
    }

    #[test]
    fn verifies_webhook_signatures() {
        let connector = WhatsAppConnector::new(
            MockTransport::new(vec![]),
            &config(),
            SecretString::new("token"),
        )
        .unwrap();
        let body = br#"{"object":"whatsapp_business_account"}"#;
        let signature = crypto::hmac_sha256_hex("appsecret", body);
        connector
            .verify_signature(body, &format!("sha256={signature}"))
            .unwrap();
        assert!(connector.verify_signature(body, "sha256=deadbeef").is_err());
    }
}

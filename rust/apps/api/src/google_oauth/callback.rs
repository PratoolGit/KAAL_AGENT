//! Loopback redirect listener for the Google authorization-code flow.
//!
//! The listener binds `127.0.0.1` on an ephemeral port for the lifetime of a
//! single authorization, so the redirect URI never collides with an app port and
//! nothing outside this machine can reach it. The only credential accepted by
//! the listener is the single-use `state` value created with the flow; a
//! mismatched state is answered with `400` and the listener keeps waiting.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::time::Duration;

use kaal_core::{KaalError, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

/// Path Google redirects to. Google allows any port on `http://127.0.0.1` for
/// "Desktop app" OAuth clients, which is why the port can be ephemeral.
pub const CALLBACK_PATH: &str = "/oauth2callback";

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const MAX_ATTEMPTS: usize = 16;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// A bound, single-shot loopback callback endpoint.
pub struct LoopbackCallback {
    listener: TcpListener,
    port: u16,
}

/// What arrived on the callback port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackResult {
    /// The provider returned an authorization code.
    Code(String),
    /// The user (or the provider) refused the consent screen.
    Denied(String),
}

/// Parsed request line of one callback request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackQuery {
    pub path: String,
    pub params: BTreeMap<String, String>,
}

/// Result of inspecting the callback parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackOutcome {
    Accepted { code: String },
    Denied { reason: String },
    Rejected { reason: String },
}

impl LoopbackCallback {
    /// Bind an ephemeral port on the IPv4 loopback interface only.
    pub async fn bind() -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| {
                KaalError::Network(format!(
                    "cannot open a local callback port for Google sign-in: {error}"
                ))
            })?;
        let port = listener
            .local_addr()
            .map_err(|error| KaalError::Network(format!("callback port has no address: {error}")))?
            .port();
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// `http://127.0.0.1:<ephemeral>/oauth2callback`.
    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}{CALLBACK_PATH}", self.port)
    }

    /// Serve the redirect and return the authorization code.
    ///
    /// Cancelling `cancel` (or nobody returning before `timeout`) closes the
    /// listener and reports a distinct error, so the caller can tell a
    /// cancellation from a failure.
    pub async fn wait_for_code(
        self,
        expected_state: &str,
        cancel: CancellationToken,
        timeout: Duration,
    ) -> Result<CallbackResult> {
        let deadline = tokio::time::Instant::now() + timeout;
        for _ in 0..MAX_ATTEMPTS {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(timeout_error(timeout));
            }
            let accepted = tokio::select! {
                _ = cancel.cancelled() => return Err(KaalError::Cancelled),
                result = tokio::time::timeout(remaining, self.listener.accept()) => {
                    match result {
                        Err(_) => return Err(timeout_error(timeout)),
                        Ok(Err(error)) => {
                            return Err(KaalError::Network(format!(
                                "the local callback listener failed: {error}"
                            )));
                        }
                        Ok(Ok(accepted)) => accepted,
                    }
                }
            };
            let (mut stream, _) = accepted;
            let Some(head) = read_request_head(&mut stream).await else {
                respond(
                    &mut stream,
                    "400 Bad Request",
                    &page(false, "Unreadable request", UNREADABLE),
                )
                .await;
                continue;
            };
            let Some(query) = parse_request_head(&head) else {
                respond(
                    &mut stream,
                    "400 Bad Request",
                    &page(false, "Unreadable request", UNREADABLE),
                )
                .await;
                continue;
            };
            if query.path != CALLBACK_PATH {
                respond(
                    &mut stream,
                    "404 Not Found",
                    &page(
                        false,
                        "Not found",
                        "This port only serves the KAAL Google sign-in callback.",
                    ),
                )
                .await;
                continue;
            }
            match evaluate(&query.params, expected_state) {
                CallbackOutcome::Accepted { code } => {
                    respond(&mut stream, "200 OK", &page(true, "Google sign-in complete", "KAAL received the authorization. You can close this window and return to the app.")).await;
                    return Ok(CallbackResult::Code(code));
                }
                CallbackOutcome::Denied { reason } => {
                    respond(&mut stream, "200 OK", &page(false, "Sign-in cancelled", "Google reported that the request was refused. You can close this window and return to KAAL.")).await;
                    return Ok(CallbackResult::Denied(reason));
                }
                CallbackOutcome::Rejected { reason } => {
                    respond(
                        &mut stream,
                        "400 Bad Request",
                        &page(false, "Sign-in request rejected", &reason),
                    )
                    .await;
                    continue;
                }
            }
        }
        Err(KaalError::Auth(
            "too many unexpected requests reached the local sign-in callback".into(),
        ))
    }
}

const UNREADABLE: &str =
    "The sign-in response could not be read. Return to KAAL and start the connection again.";

fn timeout_error(timeout: Duration) -> KaalError {
    // `Timeout` carries the number of seconds for logs; the UI renders its own
    // wording from the flow status.
    KaalError::Timeout(timeout.as_secs().max(1))
}

/// Parse the request line and query string of a callback request.
pub fn parse_request_head(head: &str) -> Option<CallbackQuery> {
    let line = head.lines().next()?.trim_end();
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" && method != "HEAD" {
        return None;
    }
    let target = parts.next()?;
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    Some(CallbackQuery {
        path: path.to_string(),
        params: parse_query(query),
    })
}

/// Decode `application/x-www-form-urlencoded` query parameters.
pub fn parse_query(query: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let Some(key) = percent_decode(raw_key) else {
            continue;
        };
        let Some(value) = percent_decode(raw_value) else {
            continue;
        };
        params.insert(key, value);
    }
    params
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' => {
                let hex = bytes.get(index + 1..index + 3)?;
                let value = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
                out.push(value);
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Decide what a callback means. State is checked before anything else, so a
/// request carrying someone else's code never completes this flow.
pub fn evaluate(params: &BTreeMap<String, String>, expected_state: &str) -> CallbackOutcome {
    let provided_state = params.get("state").map(String::as_str).unwrap_or_default();
    if expected_state.is_empty() || !constant_time_eq(provided_state, expected_state) {
        return CallbackOutcome::Rejected {
            reason: "The sign-in response did not belong to this request. Nothing was connected."
                .into(),
        };
    }
    if let Some(error) = params.get("error").filter(|value| !value.trim().is_empty()) {
        let description = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or_default()
            .trim();
        let reason = if description.is_empty() {
            error.clone()
        } else {
            format!("{error}: {description}")
        };
        return CallbackOutcome::Denied {
            reason: truncate(&reason, 300),
        };
    }
    match params.get("code").map(String::as_str) {
        Some(code) if !code.trim().is_empty() => CallbackOutcome::Accepted {
            code: code.to_string(),
        },
        _ => CallbackOutcome::Rejected {
            reason: "Google returned no authorization code. Start the connection again.".into(),
        },
    }
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

async fn read_request_head(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        let read = tokio::time::timeout(READ_TIMEOUT, stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if buffer.len() > MAX_REQUEST_BYTES {
            return None;
        }
    }
    Some(String::from_utf8_lossy(&buffer).to_string())
}

async fn respond(stream: &mut TcpStream, status: &str, html: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

/// Self-contained result page: no scripts, no network assets, escaped text.
pub fn page(ok: bool, title: &str, detail: &str) -> String {
    let accent = if ok { "#34d399" } else { "#f87171" };
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>KAAL</title>
<style>
  body {{ margin: 0; min-height: 100vh; display: grid; place-items: center;
         background: #08090d; color: #eceef5;
         font-family: 'Segoe UI', system-ui, sans-serif; }}
  main {{ max-width: 460px; padding: 32px; text-align: center; }}
  h1 {{ font-size: 18px; font-weight: 600; margin: 0 0 10px; color: {accent}; }}
  p {{ margin: 0; color: #9aa1b4; font-size: 14px; line-height: 1.6; }}
  button {{ margin-top: 22px; padding: 9px 18px; border-radius: 10px;
            border: 1px solid #2a2f3d; background: #161a24; color: #eceef5;
            font-size: 13px; cursor: pointer; }}
</style></head><body><main>
<h1>{title}</h1><p>{detail}</p>
<button onclick="window.close()">Close this window</button>
</main></body></html>"#,
        accent = accent,
        title = escape_html(title),
        detail = escape_html(detail),
    )
}

fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn truncate(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

    #[test]
    fn request_line_is_parsed_with_decoded_query() {
        let query = parse_request_head(
            "GET /oauth2callback?code=4%2F0Aabc&state=xyz%2B1&scope=openid+email HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n",
        )
        .expect("parsed");
        assert_eq!(query.path, "/oauth2callback");
        assert_eq!(query.params.get("code").unwrap(), "4/0Aabc");
        assert_eq!(query.params.get("state").unwrap(), "xyz+1");
        assert_eq!(query.params.get("scope").unwrap(), "openid email");
    }

    #[test]
    fn non_get_requests_are_ignored() {
        assert!(
            parse_request_head("POST /oauth2callback HTTP/1.1\r\n\r\n").is_none(),
            "only GET and HEAD are served"
        );
        assert!(parse_request_head("").is_none());
    }

    #[test]
    fn query_decoding_rejects_malformed_percent_escapes() {
        let decoded = parse_query("code=%ZZ&state=ok");
        assert_eq!(decoded.get("state").unwrap(), "ok");
        assert!(!decoded.contains_key("code"));
    }

    #[test]
    fn a_matching_state_and_code_are_accepted() {
        let outcome = evaluate(&params(&[("code", "4/0Ab"), ("state", "abc123")]), "abc123");
        assert_eq!(
            outcome,
            CallbackOutcome::Accepted {
                code: "4/0Ab".into()
            }
        );
    }

    #[test]
    fn a_foreign_state_is_rejected_before_the_code_is_read() {
        let outcome = evaluate(
            &params(&[("code", "4/0Ab"), ("state", "attacker")]),
            "abc123",
        );
        match outcome {
            CallbackOutcome::Rejected { reason } => {
                assert!(reason.contains("did not belong"), "{reason}");
            }
            other => panic!("unexpected outcome {other:?}"),
        }
    }

    #[test]
    fn a_missing_state_is_rejected() {
        assert!(matches!(
            evaluate(&params(&[("code", "x")]), "abc123"),
            CallbackOutcome::Rejected { .. }
        ));
        assert!(matches!(
            evaluate(&params(&[("code", "x"), ("state", "abc123")]), ""),
            CallbackOutcome::Rejected { .. }
        ));
    }

    #[test]
    fn a_provider_error_is_a_cancellation() {
        let outcome = evaluate(
            &params(&[
                ("error", "access_denied"),
                ("error_description", "The user denied access"),
                ("state", "abc123"),
            ]),
            "abc123",
        );
        assert_eq!(
            outcome,
            CallbackOutcome::Denied {
                reason: "access_denied: The user denied access".into()
            }
        );
    }

    #[test]
    fn an_empty_code_is_rejected() {
        assert!(matches!(
            evaluate(&params(&[("code", " "), ("state", "abc123")]), "abc123"),
            CallbackOutcome::Rejected { .. }
        ));
    }

    #[test]
    fn result_pages_escape_reflected_text() {
        let html = page(false, "<script>alert(1)</script>", "detail & more");
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("detail &amp; more"));
    }

    #[tokio::test]
    async fn the_listener_binds_only_loopback_on_an_ephemeral_port() {
        let callback = LoopbackCallback::bind().await.unwrap();
        assert_ne!(callback.port(), 0);
        assert_eq!(
            callback.redirect_uri(),
            format!("http://127.0.0.1:{}/oauth2callback", callback.port())
        );
    }

    #[tokio::test]
    async fn a_real_redirect_completes_the_flow_once() {
        let callback = LoopbackCallback::bind().await.unwrap();
        let redirect = callback.redirect_uri();
        let waiting = tokio::spawn(callback.wait_for_code(
            "state-1",
            CancellationToken::new(),
            Duration::from_secs(10),
        ));

        // A mismatched state is answered with 400 and does not complete the flow.
        let rejected = http_get(&format!("{redirect}?code=bad&state=other")).await;
        assert!(rejected.contains("400 Bad Request"), "{rejected}");
        assert!(!waiting.is_finished());

        let accepted = http_get(&format!("{redirect}?code=4%2F0Aabc&state=state-1")).await;
        assert!(accepted.contains("200 OK"), "{accepted}");
        let result = waiting.await.unwrap().unwrap();
        assert_eq!(result, CallbackResult::Code("4/0Aabc".into()));
    }

    #[tokio::test]
    async fn an_unrelated_path_does_not_complete_the_flow() {
        let callback = LoopbackCallback::bind().await.unwrap();
        let port = callback.port();
        let waiting = tokio::spawn(callback.wait_for_code(
            "state-2",
            CancellationToken::new(),
            Duration::from_secs(10),
        ));
        let missing = http_get(&format!("http://127.0.0.1:{port}/favicon.ico")).await;
        assert!(missing.contains("404 Not Found"), "{missing}");
        assert!(!waiting.is_finished());
        let done = http_get(&format!(
            "http://127.0.0.1:{port}/oauth2callback?code=ok&state=state-2"
        ))
        .await;
        assert!(done.contains("200 OK"));
        assert_eq!(
            waiting.await.unwrap().unwrap(),
            CallbackResult::Code("ok".into())
        );
    }

    #[tokio::test]
    async fn a_denied_consent_is_reported_separately_from_success() {
        let callback = LoopbackCallback::bind().await.unwrap();
        let redirect = callback.redirect_uri();
        let waiting = tokio::spawn(callback.wait_for_code(
            "state-3",
            CancellationToken::new(),
            Duration::from_secs(10),
        ));
        let response = http_get(&format!("{redirect}?error=access_denied&state=state-3")).await;
        assert!(response.contains("Sign-in cancelled"), "{response}");
        assert_eq!(
            waiting.await.unwrap().unwrap(),
            CallbackResult::Denied("access_denied".into())
        );
    }

    #[tokio::test]
    async fn cancellation_closes_the_listener() {
        let callback = LoopbackCallback::bind().await.unwrap();
        let cancel = CancellationToken::new();
        let waiting = tokio::spawn(callback.wait_for_code(
            "state-4",
            cancel.clone(),
            Duration::from_secs(30),
        ));
        cancel.cancel();
        let error = waiting.await.unwrap().unwrap_err();
        assert!(matches!(error, KaalError::Cancelled), "{error}");
    }

    #[tokio::test]
    async fn the_listener_times_out_when_nobody_returns() {
        let callback = LoopbackCallback::bind().await.unwrap();
        let error = callback
            .wait_for_code(
                "state-5",
                CancellationToken::new(),
                Duration::from_millis(150),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, KaalError::Timeout(_)), "{error}");
    }

    /// Minimal HTTP/1.1 GET so the test exercises the real listener.
    async fn http_get(url: &str) -> String {
        let without_scheme = url.trim_start_matches("http://");
        let (authority, path) = without_scheme
            .split_once('/')
            .unwrap_or((without_scheme, ""));
        let mut stream = TcpStream::connect(authority).await.expect("connect");
        let request = format!("GET /{path} HTTP/1.1\r\nHost: {authority}\r\n\r\n");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await.expect("read");
        String::from_utf8_lossy(&response).to_string()
    }
}

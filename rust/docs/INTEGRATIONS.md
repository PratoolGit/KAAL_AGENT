# Integrations

Every connector resolves its credential from the OS vault at call time, calls the
provider's official API, and is only reported as `connected` after a real request
succeeds. A saved configuration is not a connection.

| Kind (`kind` in the API) | Auth | Verification call | Agent actions |
| --- | --- | --- | --- |
| `gmail` | OAuth refresh token + client id/secret | `GET /gmail/v1/users/me/profile` | `list_messages`, `get_message`, `send_message` |
| `google_calendar` | OAuth refresh token | `GET /calendar/v3/users/me/calendarList` | `list_events`, `create_event` |
| `google_drive` | OAuth refresh token | `GET /drive/v3/about` | `list_files` |
| `google_sheets` | OAuth refresh token | `GET /v4/spreadsheets/{id}` | `get_values`, `append_values` |
| `github` | PAT (optional Enterprise `base_url`) | `GET /user` | `get_repo`, `list_issues`, `create_issue`, `list_pull_requests`, `get_file` |
| `whatsapp` | system-user token + `phone_number_id` | Graph phone-number node | `send_text`, `list_templates`, `mark_read` |
| `mongodb` | connection string + `database` | `ping` | `collections`, `find`, `insert` |
| `postgresql` | connection string, `max_rows` | `SELECT 1` | `tables`, `query` |
| `onedrive` | OAuth refresh token | `GET /me/drive` | `list_folder`, `upload_text` |
| `dropbox` | OAuth refresh token | `POST /2/users/get_current_account` | `list_files`, `download_text`, `upload_text` |
| `rest_api` | `base_url` + `auth_header` + token | configured health path | `get`, `request` |

WhatsApp uses the official Business Platform (Cloud API) only.

## Sign-in flow (OAuth connectors)

1. **Settings → Integrations → Connect** opens the connector modal. The *Sign in*
   tab asks for an OAuth client id and secret from the provider's console; the
   *Paste a token* tab accepts a refresh token you already hold.
2. `POST /api/integrations/oauth/start` creates a pending flow: random `state`,
   PKCE verifier, client id/secret, redirect URI and non-secret settings, kept in
   memory for ten minutes.
3. The window opens the provider's consent page. The provider redirects to
   `GET /api/integrations/oauth/callback?code=…&state=…`.
4. The callback looks up the flow by `state` (single use — an unknown or reused
   state is rejected with an explanatory page), exchanges the code for tokens,
   writes the refresh token to the vault, saves the settings, then runs the same
   verification call as the token path.
5. Only after verification succeeds does the row become `connected`, the
   connector's actions get registered as agent tools, and an
   `integration.status` event is emitted to the UI.

Google and Microsoft/Dropbox all use PKCE (`S256`); the client secret is still
sent because Google's "desktop app" clients require it. The redirect URI must be
added to the provider's allowed list — the modal shows the exact value to paste.

## Status model

`GET /api/integrations` returns each row with a derived `status`:

| Status | Meaning |
| --- | --- |
| `connected` | last verification succeeded |
| `expired` | the provider answered that re-authorisation is needed |
| `error` | last verification failed; `lastError` holds the provider message |
| `disconnected` | configured, credential removed |
| `disabled` | switched off by the user |

`POST /api/integrations/{id}/test` re-runs verification, updates the row and
registers or removes tools accordingly. `POST /api/integrations/{id}/disconnect`
deletes the vault entry, keeps the configuration for a later reconnect, and
unregisters the tools. `DELETE /api/integrations/{id}` removes everything.

## Tools and permissions

Each verified connection contributes tool specs named `<connector>.<action>`
with a risk level. Write actions (`send`, `create`, `update`, `delete`,
`upload`, `append`, `query` that mutates) require approval when the agent's
autonomy is below `execute`. Tool registration and removal is centralised in
`verify_and_record_state`, so a credential rotation or disconnect immediately
changes what the model can call — it never keeps a stale schema.

## Secrets

- Tokens live only in the OS credential vault (Windows Credential Manager,
  libsecret on Linux). SQLite stores the vault *key name*, never the value.
- Connector errors are redacted through `kaal_core::text::redact_secrets` before
  they reach a log, an event or the UI.
- The API never returns a secret; the integration representation exposes only
  `hasCredential`.
- Debug/`Display` implementations for credential types print a placeholder;
  a test asserts that the secret value does not appear.

## Verification status

Covered by automated tests (stub providers speaking the documented REST shapes,
real SQLite, real vault): GitHub, Gmail, Calendar, Drive, Sheets, OneDrive,
Dropbox, Postgres and MongoDB connection paths, plus the whole OAuth state/PKCE
machine and the connect → verify → tools → disconnect lifecycle.

**Not exercised against live accounts here** (no credentials in CI): every
provider above. Treat the first real connection of each as a smoke test. To do
that: connect the account, press **Test**, and confirm the detail line names the
endpoint that answered.

## Troubleshooting

| Symptom | Cause |
| --- | --- |
| `redirect_uri_mismatch` | the callback URL is not registered with the provider |
| `invalid_grant` right after consent | the code was used twice or the flow expired (10 min) |
| `expired` status | refresh token revoked or password changed |
| `403` on Google APIs | the API is not enabled in the Cloud project |
| WhatsApp `401` | system-user token expired; generate a new permanent token |

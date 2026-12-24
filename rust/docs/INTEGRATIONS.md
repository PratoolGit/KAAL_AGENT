# Integrations

Every connector resolves its credential from the OS vault at call time, calls the
provider's official API, and is only reported as `connected` after a real request
succeeds. A saved configuration is not a connection.

| Kind (`kind` in the API) | Auth | Verification call | Agent actions |
| --- | --- | --- | --- |
| `gmail` | Google account sign-in (PKCE) + Gmail permission | `GET /gmail/v1/users/me/profile` | `list_messages`, `get_message`, `send_message` |
| `google_calendar` | Google account sign-in + Calendar permission | `GET /calendar/v3/users/me/calendarList` | `list_events`, `create_event` |
| `google_drive` | Google account sign-in + Drive permission | `GET /drive/v3/about` | `list_files` |
| `google_sheets` | Google account sign-in + Sheets permission | `GET /v4/spreadsheets/{id}` | `get_values`, `append_values` |
| `github` | PAT (optional Enterprise `base_url`) | `GET /user` | `get_repo`, `list_issues`, `create_issue`, `list_pull_requests`, `get_file` |
| `whatsapp` | system-user token + `phone_number_id` | Graph phone-number node | `send_text`, `list_templates`, `mark_read` |
| `mongodb` | connection string + `database` | `ping` | `collections`, `find`, `insert` |
| `postgresql` | connection string, `max_rows` | `SELECT 1` | `tables`, `query` |
| `onedrive` | OAuth refresh token | `GET /me/drive` | `list_folder`, `upload_text` |
| `dropbox` | OAuth refresh token | `POST /2/users/get_current_account` | `list_files`, `download_text`, `upload_text` |
| `rest_api` | `base_url` + `auth_header` + token | configured health path | `get`, `request` |

WhatsApp uses the official Business Platform (Cloud API) only.

## Sign-in flows

### Google: one account, permissions added as you need them

Gmail, Drive, Calendar and Sheets are authorized through a single connected
Google account, from **Settings → Integrations → Google account**:

1. *Connect Google* asks only for `openid email profile`. The consent page opens
   in your **default browser** — never an embedded window — and the code returns
   to `http://127.0.0.1:<ephemeral>/oauth2callback`, a loopback listener that
   exists for that one authorization.
2. The flow uses a 256-bit single-use `state` and PKCE (`S256`). A callback whose
   state does not match is answered with `400` and ignored.
3. Google's userinfo endpoint confirms the account (an unverified email is
   refused). The refresh token goes to the credential vault; SQLite keeps only
   the email, subject and granted scopes.
4. Each service is authorized later with its own consent (incremental
   authorization): *Authorize* on the Gmail/Drive/Calendar/Sheets card. The
   granted scope is recorded on that integration and is checked by the connector
   before any action runs.
5. A service only becomes `connected` — and only then contributes agent tools —
   after a real API call succeeds.

`POST /api/integrations/oauth/start` refuses Google kinds on purpose: there is one
Google sign-in path, and it is not the in-app window. Setup, scopes, the API and
troubleshooting are documented in [Google account](GOOGLE_ACCOUNT.md).

### OneDrive and Dropbox: in-app window

1. The connector modal's *Sign in* tab asks for an OAuth client id and secret from
   the provider's console; the *Paste a token* tab accepts a token you already hold.
2. `POST /api/integrations/oauth/start` creates a pending flow: random `state`,
   PKCE verifier, client registration, redirect URI and non-secret settings, kept
   in memory for ten minutes.
3. The window opens the provider's consent page. The provider redirects to
   `GET /api/integrations/oauth/callback?code=…&state=…`.
4. The callback looks up the flow by `state` (single use — an unknown or reused
   state is rejected with an explanatory page), exchanges the code for tokens,
   writes the token to the vault, saves the settings, then runs the same
   verification call as the token path.
5. Only after verification succeeds does the row become `connected`, the
   connector's actions get registered as agent tools, and an
   `integration.status` event is emitted to the UI.

Both use PKCE (`S256`) and send the client secret because their clients require
it. The redirect URI must be registered with the provider; the modal shows the
exact value to paste.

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

A Google service contributes tools only when the account granted that service's
scope (`granted_scopes` on the integration) *and* verification passed; the
connector refuses to build otherwise. Each verified connection contributes tool
specs named `<connector>.<action>`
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
machine and the connect → verify → tools → disconnect lifecycle. The Google
account flow additionally has its own suite — loopback callback over real TCP,
incremental consent, vault/SQLite split, refresh failure and revocation — listed
in [Google account](GOOGLE_ACCOUNT.md#tests).

**Not exercised against live accounts here** (no credentials in CI): every
provider above. Treat the first real connection of each as a smoke test. To do
that: connect the account, press **Test**, and confirm the detail line names the
endpoint that answered.

## Troubleshooting

| Symptom | Cause |
| --- | --- |
| `redirect_uri_mismatch` | the callback URL is not registered with the provider, or a Google "Web application" client was used instead of a Desktop client |
| `access_blocked` (Google) | the consent screen is in *Testing* and the account is not a test user |
| `invalid_grant` right after consent | the code was used twice or the flow expired (Google: 5 min) |
| `expired` status | refresh token revoked or password changed |
| `403` on Google APIs | the API is not enabled in the Cloud project |
| WhatsApp `401` | system-user token expired; generate a new permanent token |

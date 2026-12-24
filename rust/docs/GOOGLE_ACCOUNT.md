# Google account (native sign-in)

KAAL connects a Google account the way a modern desktop application does: the
consent page opens in the user's **default browser**, the authorization code
comes back to a **loopback listener on an ephemeral port**, and the refresh token
is stored in the OS credential vault. KAAL never renders Google's consent page in
an embedded webview, and no token ever reaches the page.

| Piece | Where |
| --- | --- |
| Flow, scopes, persistence | `apps/api/src/google_oauth/mod.rs` |
| Loopback callback listener | `apps/api/src/google_oauth/callback.rs` |
| Default-browser launcher | `apps/api/src/google_oauth/browser.rs` |
| HTTP routes | `apps/api/src/routes.rs` (`/api/google/*`) |
| Connector authorization check | `crates/kaal-integrations/src/google.rs` |
| UI panel | `apps/web/src/views/GoogleAccount.tsx` |

## Flow

1. `POST /api/google/connect` (or `POST /api/google/services/{kind}/authorize`)
   binds `127.0.0.1:0`, so the redirect URI is
   `http://127.0.0.1:<ephemeral>/oauth2callback` for this authorization only.
2. KAAL creates a 256-bit `state`, a PKCE verifier and its `S256` challenge, and
   sends the consent URL to the operating system's default browser.
3. The browser returns `?code=…&state=…` to the loopback listener. The state must
   match or the request is answered with `400` and ignored; it is single use.
4. KAAL exchanges the code with PKCE, then asks
   `https://openidconnect.googleapis.com/v1/userinfo` who the token belongs to
   and refuses an account whose email Google reports as unverified.
5. The refresh token goes to the vault (`google.account`), the non-secret
   account metadata goes to SQLite (`google.account`), and each authorized
   service integration receives its own vault copy of the credential. Each
   service is then verified with a real API call before its tools are registered.
6. The UI polls `GET /api/google/flows/{id}` and shows success, cancellation, a
   provider error or a timeout (`300 s`), plus the authorization link if the
   browser refused to open.

## Google Cloud configuration

You need one OAuth client per KAAL data folder (per installation).

1. **Create a project** in <https://console.cloud.google.com/>.
2. **Enable the APIs you want KAAL to use**: Gmail API, Google Drive API,
   Google Calendar API, Google Sheets API. Enabling an API you never authorize is
   harmless; authorizing a service whose API is disabled returns `403`.
3. **OAuth consent screen**: choose *External*, fill the app name, support email
   and developer contact. While the app is in *Testing*, add your own Google
   address under *Test users* (otherwise Google answers `access_blocked`). Gmail
   and Drive scopes are *sensitive/restricted*: publishing the app for arbitrary
   accounts requires Google verification. Personal use with test users does not.
4. **Create credentials → OAuth client ID → Application type: Desktop app**.
   Desktop clients accept `http://127.0.0.1:<any port>` as the loopback
   redirect, which is exactly what KAAL uses, so no redirect URI has to be
   registered. Do not create a "Web application" client unless you know why:
   those require exact redirect URIs and a confidential secret that a desktop app
   cannot keep.
5. Copy the **client id** (`…apps.googleusercontent.com`). The client secret of a
   Desktop client is *not* confidential; KAAL can work without it and stores it
   only in the OS vault if you supply one.

## Configuration

The client id can be supplied three ways. The first match wins:

| Source | How | Notes |
| --- | --- | --- |
| Saved locally | Settings → Integrations → Google account → *Save client* | id in SQLite, optional secret in the vault |
| Environment | `KAAL_GOOGLE_CLIENT_ID`, optional `KAAL_GOOGLE_CLIENT_SECRET` | read once per flow |
| File | `<data dir>/config/google-oauth.json` | `{"client_id": "…apps.googleusercontent.com", "client_secret": "…"}`, mode `0600` |

`GET /api/google/client` reports which source is in use and whether a secret is
stored — never the secret itself. A malformed client id is rejected before it is
saved.

The default data folder is the platform data directory KAAL uses for its SQLite
database (`KAAL_DATA_DIR` overrides it). Nothing in this folder is inside the
repository: `.kaal/`, `*.db`, `config/` and the vault are ignored by Git.

## Scopes

Basic sign-in asks for identity only. Each service is a separate, incremental
authorization (`include_granted_scopes=true`, so earlier grants are preserved).

| Action in KAAL | Scopes requested |
| --- | --- |
| Connect Google | `openid`, `email`, `profile` |
| Authorize Gmail | + `https://www.googleapis.com/auth/gmail.modify` |
| Authorize Google Drive | + `https://www.googleapis.com/auth/drive.readonly` |
| Authorize Google Calendar | + `https://www.googleapis.com/auth/calendar` |
| Authorize Google Sheets | + `https://www.googleapis.com/auth/spreadsheets` |

`access_type=offline` and `prompt=consent` are always sent, so Google returns a
refresh token on every authorization, including incremental ones. The granted
scope list from Google's token response is stored as `granted_scopes` on each
service integration and is what the connector checks before it runs.

## API

All routes require the KAAL loopback bearer token.

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/api/google/account` | identity, status, permissions, services |
| `GET` | `/api/google/client` | client id source (never the secret) |
| `POST` | `/api/google/client` | save `{clientId, clientSecret?}` |
| `DELETE` | `/api/google/client` | forget the saved client registration |
| `POST` | `/api/google/connect` | start sign-in, `{services: ["gmail", …]}` (empty = identity only) |
| `POST` | `/api/google/services/{kind}/authorize` | incremental consent for one service |
| `GET` | `/api/google/flows/{id}` | `pending`, `succeeded`, `cancelled`, `timed_out`, `error` |
| `POST` | `/api/google/flows/{id}/cancel` | cancel a pending authorization |
| `POST` | `/api/google/refresh` | re-verify the account and every authorized service |
| `POST` | `/api/google/disconnect` | revoke at Google, delete tokens, remove tools |

Example:

```json
{
  "configured": true,
  "clientId": "123-abc.apps.googleusercontent.com",
  "clientSource": "saved",
  "hasClientSecret": false,
  "connected": true,
  "status": "connected",
  "email": "me@example.com",
  "scopes": ["openid", "email", "profile", "https://www.googleapis.com/auth/gmail.modify"],
  "permissions": [
    {"scope": "openid", "label": "Basic Google profile (name, email, picture)", "granted": true, "service": null},
    {"scope": "https://www.googleapis.com/auth/calendar", "label": "Google Calendar: read and create events", "granted": false, "service": "google_calendar"}
  ],
  "services": [
    {
      "kind": "gmail",
      "authorized": true,
      "connected": true,
      "status": "connected",
      "actions": ["list_messages", "get_message", "send_message"]
    }
  ],
  "permissionsUrl": "https://myaccount.google.com/permissions"
}
```

There is no token, code, verifier or secret in any response.

## Token lifecycle

- **Storage.** Windows: Credential Manager entry `KAAL/google.account` (and one
  per authorized service). Development/portable: AES-256-GCM file vault with a
  `0600` master key. SQLite only ever holds the vault *key name*.
- **Refresh.** Access tokens are refreshed lazily by the connector and cached in
  memory until shortly before expiry. `POST /api/google/refresh` forces a refresh
  and re-verifies every authorized service.
- **Revocation.** `POST /api/google/disconnect` calls
  `https://oauth2.googleapis.com/revoke` with the refresh token, deletes every
  Google vault entry, clears `granted_scopes` on the service integrations and
  unregisters their tools. An `invalid_token` answer counts as revoked; any other
  failure is reported to the caller while local state is still cleared. You can
  also revoke KAAL from <https://myaccount.google.com/permissions>.
- **Expiry.** A rejected refresh token marks the account `expired` (the UI shows
  *Needs re-auth*), disables the affected tools and asks for a reconnect.

## Agent tools

An authorized, verified service exposes its connector actions as
`integration.<kind>.<action>` tools (for example
`integration.gmail.list_messages`). Three gates apply before an action runs:

1. **Consent** — `GoogleConnector::new` refuses to build when the stored
   `granted_scopes` lacks the scope the connector needs, so an unauthorized
   service contributes no tools at all.
2. **Registration** — tools are registered only after a real API call succeeds;
   disconnect, deletion or a failed verification unregisters them.
3. **Approval** — write actions (`send_message`, `create_event`, `append_values`)
   keep their approval requirement and risk level.

Google API keys and tokens never enter prompts, memory, audit detail or the
frontend.

## Tests

| Area | Test |
| --- | --- |
| PKCE + RFC 7636 vector | `apps/api/src/google_oauth/mod.rs` |
| State and verifier randomness | `apps/api/src/google_oauth/mod.rs` |
| Authorization URL (offline, consent, incremental, no secret) | `apps/api/src/google_oauth/mod.rs` |
| Loopback listener: real HTTP, wrong state, wrong path, denial, cancel, timeout | `apps/api/src/google_oauth/callback.rs` |
| Client id resolution (file → saved), secret never in SQLite/view | `apps/api/src/google_oauth/mod.rs` |
| Code exchange (PKCE verifier, optional secret, provider error) | `apps/api/src/google_oauth/mod.rs` |
| Identity verification (unverified email refused) | `apps/api/src/google_oauth/mod.rs` |
| Vault/SQLite split, tool registration, account switching | `apps/api/src/google_oauth/mod.rs` |
| Refresh success/failure, revocation, disconnect | `apps/api/src/google_oauth/mod.rs` |
| Connector refuses a missing scope | `crates/kaal-integrations/src/google.rs` |
| Routes: config, connect, callback, cancel, authorize, tools, disconnect, legacy flow refusal | `apps/api/tests/google_oauth.rs` |
| Panel states (unconfigured, connected, basic sign-in, per-service, failure) | `apps/web/src/views/GoogleAccount.test.tsx` |

Run them with:

```bash
cargo test -p kaal-api          # unit + API tests
cargo test -p kaal-integrations # connector authorization
(cd apps/web && npm run test)   # panel tests
```

The automated tests never contact Google: the transport is a deterministic
double, while the loopback listener, SQLite, vault and router are real.

### Manual smoke test (needs a real client id)

1. Save your Desktop-client id in **Integrations → Google account**.
2. Press **Connect Google**; your default browser opens Google's consent page.
3. Approve; the browser shows *Google sign-in complete* and KAAL shows the email.
4. Press **Authorize** on Gmail, approve again, then **Verify now**.
5. `GET /api/tools` should list `integration.gmail.list_messages`, and the
   integration row should be `connected`.
6. Press **Disconnect**; the row disappears from `/api/google/account` and the
   tools are gone. Confirm the revocation at
   <https://myaccount.google.com/permissions>.

## Troubleshooting

| Symptom | Cause |
| --- | --- |
| *Google sign-in needs an OAuth client id* | no client id saved, in the environment or in `config/google-oauth.json` |
| `redirect_uri_mismatch` | a "Web application" client was used; create a **Desktop app** client instead |
| `access_blocked` | the OAuth consent screen is in *Testing* and your account is not a test user |
| `invalid_grant` on refresh | grant revoked, password changed, or too many live refresh tokens for that client |
| no refresh token returned | consent reused without `prompt=consent`; KAAL always sends it, so this means a non-Google response |
| `403` on a Google API | the API is not enabled in the Cloud project, or the scope was not granted |
| browser does not open | no desktop session (headless/CI). Set `KAAL_BROWSER_OPENER` to a program that takes a URL, or open the link shown in the panel |
| tools missing after a successful sign-in | the service was not authorized yet — press **Authorize** on that service |

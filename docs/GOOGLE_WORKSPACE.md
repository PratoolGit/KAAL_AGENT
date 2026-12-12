# Google Workspace connection — KAAL Alpha

This guide connects one Google account to the current single-owner KAAL workspace for Gmail and Google Calendar. It does **not** use Google as the KAAL application login; the web control panel still uses the server's KAAL_API_TOKEN bootstrap.

## 1. Create and configure a Google Cloud project

1. Open Google Cloud Console and create or select a project for KAAL.
2. Enable the **Gmail API** and **Google Calendar API** for that project.
3. Configure the Google Auth Platform consent screen. Choose the intended user type and enter the app name, support email, authorized domains, and developer contact information required by Google.
4. While the app is in Testing, add the owner Google account under Test users. Do not publish the app until the consent screen and required verification work are complete.
5. Create an OAuth client ID with application type **Web application**.
6. Add this exact local redirect URI to Authorized redirect URIs:

   http://localhost:3001/oauth/google/callback

   For a hosted API, register the exact HTTPS production callback URI. The value must match KAAL_GOOGLE_REDIRECT_URI character-for-character.

## 2. Configure the KAAL API

Copy the client ID and client secret to the API service environment only. Generate a separate encryption key:

```bash
openssl rand -base64 32
```

Set these server-side environment variables:

```dotenv
KAAL_GOOGLE_CLIENT_ID=your-google-oauth-client-id
KAAL_GOOGLE_CLIENT_SECRET=your-google-oauth-client-secret
KAAL_GOOGLE_REDIRECT_URI=http://localhost:3001/oauth/google/callback
KAAL_ENCRYPTION_KEY=the-output-from-openssl-rand
KAAL_WEB_APP_URL=http://localhost:5173
```

Use a unique key for KAAL_ENCRYPTION_KEY. Never use the KAAL API token, AI provider key, or Google client secret as the encryption key. Do not put any of these variables in VITE_* variables or commit .env files. Back up the encryption key securely: losing it makes stored Google credentials undecryptable.

Apply database migrations and restart the API:

```bash
npm run db:migrate
npm run dev
```

The Google integration is server-side. The Google client secret and OAuth tokens are never sent to the browser.

## 3. Connect from KAAL

1. Open the KAAL web app and connect using the KAAL API token.
2. Open **Integrations**.
3. Under **Google Workspace**, choose **Connect Google account**.
4. Review the Google consent screen and grant the requested access.
5. Return to KAAL. The integration card should show the connected Google account email.

The OAuth flow uses a random one-time state with a ten-minute expiry, PKCE S256, offline access, and OpenID Connect account verification. The callback consumes the state once and redirects back to the frontend with only a success/failure result. It does not expose access or refresh tokens.

## 4. Requested scopes

| Scope | Purpose in KAAL |
|---|---|
| openid, email, profile | Identify the Google account and verify its email |
| gmail.readonly | Search mail and read message headers/snippets |
| gmail.compose | Create drafts and send email |
| calendar.events.owned.readonly | Read events on calendars the user owns |
| calendar.events.owned | Create events on calendars the user owns |

Google defines Gmail compose as allowing draft management and sending; it is not a draft-only scope. Gmail read-only and compose are restricted scopes. An externally distributed app may need Google's OAuth verification and a security assessment before production use. A consent screen in Testing is intended for test users only. Review Google's current scope and verification rules before publishing.

Calendar write access is limited to events on calendars the user owns. KAAL's initial event-create tool does not add attendees. It writes to the primary calendar.

## 5. Available KAAL tools

| Tool | Behavior | KAAL approval |
|---|---|---|
| gmail.search | Search mailbox and return matching message headers/snippets | Not required |
| gmail.create_draft | Create a Gmail draft | Required |
| gmail.send | Send an email | Required; high risk |
| calendar.list_events | List events in an ISO-8601 range | Not required |
| calendar.create_event | Create a timed event on the primary calendar | Required |

The agent planner exposes Google tools only while a Google connection is active. The task worker checks the registered tool, server capability policy, active Google connection and matching unexpired approval before dispatch. Approval is bound to the exact stored tool input. A task is not marked successful until the Google API returns success and KAAL persists the result.

External Gmail and Calendar operations are non-idempotent and are not automatically replayed after an ambiguous worker interruption. Review the result in Gmail/Calendar and in KAAL task history before manually creating a replacement action.

## 6. Disconnect and credential lifecycle

Use **Disconnect Google** on the Integrations page. KAAL attempts to revoke the refresh token with Google's OAuth revocation endpoint and clears the locally stored access/refresh token ciphertext. If Google's revocation endpoint is temporarily unavailable, KAAL still clears its local credentials; review the Google Account third-party access page to confirm remote access is removed.

Access and refresh tokens are encrypted with AES-256-GCM. Associated data binds the ciphertext to the KAAL workspace, Google account subject, and access/refresh token purpose. Only encrypted values are stored in PostgreSQL. The current alpha uses an environment-managed encryption key; managed KMS/HSM key rotation, automated key rollover, and production recovery procedures remain future hardening work.

## 7. Troubleshooting

- **redirect_uri_mismatch:** Register the exact callback URI in Google Cloud Console and make KAAL_GOOGLE_REDIRECT_URI identical.
- **Google connection is not configured:** Confirm the OAuth client ID, client secret, redirect URI, and 32-byte base64 encryption key are set on the API process.
- **Google account did not grant all scopes:** Reconnect and approve all listed Gmail and Calendar permissions.
- **Authorization expired or was revoked:** Reconnect the Google account from Integrations.
- **API returns a permission error:** Check that Gmail API and Calendar API are enabled in the same Google Cloud project and that the OAuth consent/test-user configuration is valid.
- **Task fails after an approved action:** Check task events and Google itself before retrying. Draft, send and event-create tools are non-idempotent and will not be blindly replayed.


## Google Drive permission

The Connections Hub additionally requests the narrow `https://www.googleapis.com/auth/drive.file` OAuth scope for Drive metadata search. This scope is limited to files created by KAAL or explicitly opened/shared with the KAAL app; it does not grant KAAL blanket access to the user's entire Drive. Existing Google connections must reconnect and consent to this additional scope. The first Drive adapter searches filenames/metadata and returns links; it does not download or index Drive file content.

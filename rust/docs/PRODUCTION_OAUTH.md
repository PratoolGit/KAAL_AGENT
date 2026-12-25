# Production OAuth Architecture

KAAL's desktop app is built around **zero manual credential setup for end users**. Ordinary users should be able to click **Connect**, authenticate in their system browser, grant least-privilege permissions, and return to KAAL immediately.

## Why self-hosted/unsigned builds currently show Advanced developer fields

In an open-source repository and unsigned local build, **OAuth client secrets must never be hardcoded or committed**. Until the product owner registers official OAuth applications and deploys a centralized OAuth broker (or injects credentials at build/environment time), the UI keeps the consumer-facing view clean and tucks manual `Client ID` / `Client Secret` fields inside a collapsed **Advanced: Self-hosted / Developer OAuth client** disclosure.

## Target consumer architecture

```
KAAL Desktop (Tauri + loopback API)
    │
    │ 1. Open system browser with PKCE code_challenge + 256-bit state
    ▼
KAAL OAuth Broker (HTTPS backend owned by product owner)
    │  • Stores provider client_id & client_secret in managed secrets
    │  • Enforces strict redirect URI allowlist
    │  • Exchanges authorization code for tokens (server-side)
    │  • Never leaks client secrets to desktop clients or logs
    ▼
Provider (Google, GitHub, Microsoft, Slack, Discord, Notion)
    │
    │ 2. User signs in and approves least-privilege scopes
    ▼
127.0.0.1:<ephemeral-port>/oauth2callback (or custom scheme kaal://oauth)
    │
    │ 3. Tokens stored strictly in OS Credential Vault (Windows Credential Manager)
    ▼
KAAL Desktop (verified live API call before showing "Connected")
```

## Credential resolution order (current backend)

For Google (`rust/apps/api/src/google_oauth/`):
1. Saved on-machine client (`POST /api/google/client`, secret kept in OS vault).
2. Environment variables: `KAAL_GOOGLE_CLIENT_ID` and (optional for Desktop clients) `KAAL_GOOGLE_CLIENT_SECRET`.
3. Bundled config file: `config/google-oauth.json`.

## Provider verification & publishing requirements

| Provider | OAuth type | Production checklist before distributing to end users |
| --- | --- | --- |
| **Google** (Drive, Gmail, Calendar, Sheets) | Desktop / Web OAuth 2.0 + PKCE | Register app in Google Cloud Console, publish consent screen, pass **Google OAuth verification** + restricted-scope security assessment (CASA) for Gmail/Drive, provide Privacy Policy & Terms URLs. |
| **GitHub** | GitHub App or OAuth App | Register app under org; use GitHub App for fine-grained least-privilege repository scopes and expiring user tokens. |
| **Microsoft** (OneDrive, Outlook, Calendar) | Entra ID (Azure AD) App | Configure public client redirect (`http://127.0.0.1`) and request delegated Microsoft Graph scopes; verify publisher domain. |
| **Slack** | Slack App (OAuth v2) | Register HTTPS redirect URI on OAuth broker and submit to Slack App Directory (or distribute per workspace). |
| **Discord** | Discord OAuth2 | Configure OAuth broker redirect URI and minimal bot/user scopes. |
| **Notion** | Public Integration (OAuth 2.0) | Register HTTPS redirect URI on OAuth broker and complete Notion integration review. |

## Security invariants

- Authorization Code flow with **PKCE (S256)** and **single-use 256-bit `state`** validation.
- **No tokens in SQLite, localStorage, query strings, or logs** — OS Credential Vault only.
- **Real verification before Connected**: `Connected` is only recorded after a live API probe succeeds.
- **Revocation on Disconnect**: KAAL attempts upstream grant revocation and deletes local vault entries immediately.

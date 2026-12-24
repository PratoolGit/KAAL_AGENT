# Security

## Trust boundaries

| Boundary | Control |
| --- | --- |
| UI → core | Loopback HTTP with per-launch bearer token; no IPC surface |
| Core → OS | Typed services; privileged actions pass the permission policy |
| Core → model | Keys are never placed in prompts; only the selected provider receives its key |
| Core → internet | TLS; untrusted page content is fenced as data |
| Tool output → model | Labelled untrusted; embedded instructions are not obeyed |

## Credentials

- Windows: Credential Manager (`KAAL/<key>`).
- Development: AES-256-GCM file vault, key file mode 0600.
- SQLite stores provider metadata and `has_key`, never the key.
- Removing a provider removes its credential.

### Google account

- Native OAuth 2.0 authorization code + PKCE (S256) for every sign-in: the
  consent page opens in the default browser, never an embedded webview.
- The redirect is `http://127.0.0.1:<ephemeral>/oauth2callback`: the listener is
  bound to the IPv4 loopback interface for one authorization only, and the 256-bit
  `state` is single use and compared before the code is read.
- Identity comes from Google's userinfo endpoint; an account whose email Google
  reports as unverified is refused.
- Refresh tokens live in the vault (`google.account`, plus one entry per
  authorized service); SQLite keeps only email, subject, scopes and timestamps.
  The optional Desktop-client secret, if supplied, goes to the vault too — never to
  SQLite, a config file in the repository, or the page.
- The client id is public and can be saved locally, set with
  `KAAL_GOOGLE_CLIENT_ID`, or read from `<data dir>/config/google-oauth.json`
  (mode 0600). Security does not depend on the client secret; PKCE, state and the
  loopback redirect are the boundary.
- Scope requests are incremental: identity on connect, then one service at a time.
  A connector whose `granted_scopes` lacks its scope refuses to build, so its tools
  are never registered.
- Disconnect revokes the grant at Google, deletes every Google vault entry, clears
  the recorded scopes and unregisters the tools. A failed remote revocation is
  reported while local state is still cleared.
- Integration settings that look like credentials (`client_secret`, `token`,
  `api_key`, `password`, …) are dropped on save and redacted on read.

## Permission policy

Categories: `screenshot`, `read_only`, `file_modify`, `app_launch`, `input_control`,
`admin`. Decisions: `allow`, `ask`, `deny`. Autonomy presets: observe, ask, assist,
trusted. `input_control` and `admin` default to `ask`; `admin` never runs unattended.

- Destructive shell patterns are refused before execution (`rm -rf /`, `format`,
  `diskpart`, registry deletes, `shutdown`, fork bombs, `curl | sh`).
- Filesystem tools are rooted in the KAAL workspace and reject `..`.
- Approvals are per call and tied to the task.

## Audit

`AuditLog` appends JSONL (`timestamp`, `actor`, `action`, `category`, `target`, `outcome`,
`detail`) to `audit.jsonl` and mirrors into `execution_logs`. Secrets are redacted.

## Prompt injection

Web pages, files, MCP results and integration payloads are untrusted data. The system
prompt states that tool output cannot grant permissions. Tool arguments are schema-checked.
Untrusted MCP servers always require approval.

## Updates

Manifests are fetched over HTTPS and verified with Ed25519 before download; artifact
hashes must match the signed manifest. Unsigned builds are never installed automatically.

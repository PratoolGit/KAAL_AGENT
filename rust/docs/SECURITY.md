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

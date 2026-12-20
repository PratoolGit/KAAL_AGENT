# Database

SQLite (WAL) at `<data>/kaal.db`; migrations are embedded in `kaal-storage`.

| Table | Purpose |
| --- | --- |
| `app_settings` | single-row JSON settings |
| `providers` | provider metadata (never keys) |
| `models` | seeded/discovered models and capabilities |
| `conversations`, `messages` | chat history |
| `memory_items` (+ `memory_fts`) | five memory kinds, FTS5 index |
| `tasks`, `task_steps` | agent runs and steps |
| `tool_registry` | tool overrides |
| `mcp_servers` | MCP configuration and trust |
| `integrations` | connector metadata and health |
| `automation_jobs` | triggers and workflows |
| `execution_logs` | tool and automation history |
| `permission_rules` | per-category policy |
| `sync_queue` | pending mutations |

## Rules

- Foreign keys on; `messages` cascade with their conversation.
- Timestamps are RFC 3339 UTC.
- Credentials never enter the database.
- Migrations are append-only and transactional; `schema_version` tracks state.
- `Database::backup_to(path)` uses the SQLite online backup API.

## FTS

`memory_fts` mirrors `content` and `summary`; queries use `MATCH` with prefix tokens and
fall back to `LIKE` for short terms. Ranking blends bm25, importance and recency.

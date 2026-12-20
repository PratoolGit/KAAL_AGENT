-- KAAL core schema. Credentials never appear here; only credential *keys*.

CREATE TABLE IF NOT EXISTS app_settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS providers (
    id             TEXT PRIMARY KEY,
    kind           TEXT NOT NULL,
    name           TEXT NOT NULL,
    base_url       TEXT NOT NULL,
    credential_key TEXT,
    enabled        INTEGER NOT NULL DEFAULT 1,
    headers        TEXT NOT NULL DEFAULT '{}',
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS models (
    provider_id      TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
    model_id         TEXT NOT NULL,
    display_name     TEXT NOT NULL,
    context_window   INTEGER NOT NULL DEFAULT 8192,
    max_output_tokens INTEGER NOT NULL DEFAULT 2048,
    input_cost       REAL NOT NULL DEFAULT 0,
    output_cost      REAL NOT NULL DEFAULT 0,
    capabilities     TEXT NOT NULL DEFAULT '{}',
    latency_class    TEXT NOT NULL DEFAULT 'balanced',
    coding_score     INTEGER NOT NULL DEFAULT 50,
    reasoning_score  INTEGER NOT NULL DEFAULT 50,
    source           TEXT NOT NULL DEFAULT 'builtin',
    enabled          INTEGER NOT NULL DEFAULT 1,
    last_seen_at     TEXT,
    PRIMARY KEY (provider_id, model_id)
);

CREATE TABLE IF NOT EXISTS conversations (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL,
    model      TEXT,
    pinned     INTEGER NOT NULL DEFAULT 0,
    archived   INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS conversations_updated_idx ON conversations(updated_at DESC);

CREATE TABLE IF NOT EXISTS messages (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role            TEXT NOT NULL,
    content         TEXT NOT NULL,
    reasoning       TEXT,
    tool_calls      TEXT NOT NULL DEFAULT '[]',
    tool_call_id    TEXT,
    attachments     TEXT NOT NULL DEFAULT '[]',
    model           TEXT,
    provider_id     TEXT,
    tokens_in       INTEGER,
    tokens_out      INTEGER,
    status          TEXT NOT NULL DEFAULT 'complete',
    error           TEXT,
    created_at      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS messages_conversation_idx ON messages(conversation_id, created_at);

CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
    content,
    message_id UNINDEXED,
    conversation_id UNINDEXED,
    tokenize = 'porter unicode61'
);

CREATE TRIGGER IF NOT EXISTS messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts(content, message_id, conversation_id)
    VALUES (new.content, new.id, new.conversation_id);
END;

CREATE TRIGGER IF NOT EXISTS messages_fts_delete AFTER DELETE ON messages BEGIN
    DELETE FROM messages_fts WHERE message_id = old.id;
END;

CREATE TRIGGER IF NOT EXISTS messages_fts_update AFTER UPDATE OF content ON messages BEGIN
    DELETE FROM messages_fts WHERE message_id = old.id;
    INSERT INTO messages_fts(content, message_id, conversation_id)
    VALUES (new.content, new.id, new.conversation_id);
END;

CREATE TABLE IF NOT EXISTS memory_items (
    id                     TEXT PRIMARY KEY,
    kind                   TEXT NOT NULL,
    content                TEXT NOT NULL,
    summary                TEXT,
    source_conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
    tags                   TEXT NOT NULL DEFAULT '[]',
    importance             REAL NOT NULL DEFAULT 0.5,
    confidence             REAL NOT NULL DEFAULT 0.7,
    content_hash           TEXT NOT NULL,
    access_count           INTEGER NOT NULL DEFAULT 0,
    superseded_by          TEXT,
    created_at             TEXT NOT NULL,
    updated_at             TEXT NOT NULL,
    expires_at             TEXT,
    last_accessed_at       TEXT
);
CREATE INDEX IF NOT EXISTS memory_kind_idx ON memory_items(kind, updated_at DESC);
CREATE INDEX IF NOT EXISTS memory_hash_idx ON memory_items(content_hash);

CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
    content,
    memory_id UNINDEXED,
    tokenize = 'porter unicode61'
);

CREATE TRIGGER IF NOT EXISTS memory_fts_insert AFTER INSERT ON memory_items BEGIN
    INSERT INTO memory_fts(content, memory_id) VALUES (new.content, new.id);
END;

CREATE TRIGGER IF NOT EXISTS memory_fts_delete AFTER DELETE ON memory_items BEGIN
    DELETE FROM memory_fts WHERE memory_id = old.id;
END;

CREATE TRIGGER IF NOT EXISTS memory_fts_update AFTER UPDATE OF content ON memory_items BEGIN
    DELETE FROM memory_fts WHERE memory_id = old.id;
    INSERT INTO memory_fts(content, memory_id) VALUES (new.content, new.id);
END;

CREATE TABLE IF NOT EXISTS tasks (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
    objective       TEXT NOT NULL,
    mode            TEXT NOT NULL,
    status          TEXT NOT NULL,
    summary         TEXT,
    result          TEXT,
    error           TEXT,
    total_steps     INTEGER NOT NULL DEFAULT 0,
    completed_steps INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    completed_at    TEXT
);
CREATE INDEX IF NOT EXISTS tasks_status_idx ON tasks(status, updated_at DESC);

CREATE TABLE IF NOT EXISTS task_steps (
    id           TEXT PRIMARY KEY,
    task_id      TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    idx          INTEGER NOT NULL,
    title        TEXT NOT NULL,
    tool         TEXT NOT NULL,
    arguments    TEXT NOT NULL DEFAULT '{}',
    status       TEXT NOT NULL DEFAULT 'pending',
    result       TEXT,
    error        TEXT,
    attempts     INTEGER NOT NULL DEFAULT 0,
    verification TEXT,
    started_at   TEXT,
    finished_at  TEXT
);
CREATE INDEX IF NOT EXISTS task_steps_task_idx ON task_steps(task_id, idx);

CREATE TABLE IF NOT EXISTS approvals (
    id          TEXT PRIMARY KEY,
    task_id     TEXT REFERENCES tasks(id) ON DELETE CASCADE,
    step_id     TEXT,
    tool        TEXT NOT NULL,
    arguments   TEXT NOT NULL DEFAULT '{}',
    category    TEXT NOT NULL,
    risk        TEXT NOT NULL,
    summary     TEXT NOT NULL,
    action_hash TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'pending',
    created_at  TEXT NOT NULL,
    decided_at  TEXT
);

CREATE TABLE IF NOT EXISTS tool_registry (
    name              TEXT PRIMARY KEY,
    description       TEXT NOT NULL,
    input_schema      TEXT NOT NULL DEFAULT '{}',
    category          TEXT NOT NULL,
    risk              TEXT NOT NULL,
    requires_approval INTEGER NOT NULL DEFAULT 1,
    source            TEXT NOT NULL DEFAULT 'builtin',
    enabled           INTEGER NOT NULL DEFAULT 1,
    updated_at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mcp_servers (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    transport      TEXT NOT NULL,
    command        TEXT,
    args           TEXT NOT NULL DEFAULT '[]',
    url            TEXT,
    credential_key TEXT,
    env            TEXT NOT NULL DEFAULT '{}',
    enabled        INTEGER NOT NULL DEFAULT 0,
    trusted        INTEGER NOT NULL DEFAULT 0,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS integrations (
    id             TEXT PRIMARY KEY,
    kind           TEXT NOT NULL,
    display_name   TEXT NOT NULL,
    settings       TEXT NOT NULL DEFAULT '{}',
    credential_key TEXT,
    enabled        INTEGER NOT NULL DEFAULT 0,
    connected      INTEGER NOT NULL DEFAULT 0,
    last_checked_at TEXT,
    last_error     TEXT,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS automation_jobs (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    description  TEXT,
    trigger      TEXT NOT NULL,
    steps        TEXT NOT NULL DEFAULT '[]',
    enabled      INTEGER NOT NULL DEFAULT 1,
    last_run_at  TEXT,
    next_run_at  TEXT,
    last_status  TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS automation_runs (
    id          TEXT PRIMARY KEY,
    job_id      TEXT NOT NULL REFERENCES automation_jobs(id) ON DELETE CASCADE,
    status      TEXT NOT NULL,
    started_at  TEXT NOT NULL,
    finished_at TEXT,
    output      TEXT,
    error       TEXT
);
CREATE INDEX IF NOT EXISTS automation_runs_job_idx ON automation_runs(job_id, started_at DESC);

CREATE TABLE IF NOT EXISTS execution_logs (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    kind       TEXT NOT NULL,
    actor      TEXT NOT NULL,
    summary    TEXT NOT NULL,
    detail     TEXT,
    task_id    TEXT,
    success    INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS execution_logs_created_idx ON execution_logs(created_at DESC);

CREATE TABLE IF NOT EXISTS permission_rules (
    id         TEXT PRIMARY KEY,
    category   TEXT NOT NULL,
    pattern    TEXT NOT NULL,
    decision   TEXT NOT NULL,
    note       TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_queue (
    id         TEXT PRIMARY KEY,
    entity     TEXT NOT NULL,
    entity_id  TEXT NOT NULL,
    operation  TEXT NOT NULL,
    payload    TEXT NOT NULL DEFAULT '{}',
    revision   INTEGER NOT NULL DEFAULT 1,
    attempts   INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sync_queue_created_idx ON sync_queue(created_at);

CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

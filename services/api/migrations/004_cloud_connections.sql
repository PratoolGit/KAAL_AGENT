CREATE TABLE IF NOT EXISTS cloud_database_connections (
  id uuid PRIMARY KEY,
  workspace_id uuid NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  provider_id text NOT NULL CHECK (provider_id IN (
    'mongodb_atlas','supabase','neon','railway','render','aws_rds_postgres',
    'azure_postgres','cockroachdb','aiven_postgres','postgresql_custom'
  )),
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  engine text NOT NULL CHECK (engine IN ('mongodb','postgresql')),
  host text NOT NULL,
  database_name text NOT NULL,
  secret_encrypted text NOT NULL,
  status text NOT NULL DEFAULT 'connected' CHECK (status IN ('connected','error')),
  last_tested_at timestamptz NOT NULL DEFAULT now(),
  last_error_code text,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS cloud_database_connections_workspace_idx
  ON cloud_database_connections(workspace_id, created_at DESC);

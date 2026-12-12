CREATE TABLE IF NOT EXISTS cloud_database_dataset_grants (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  connection_id uuid NOT NULL REFERENCES cloud_database_connections(id) ON DELETE CASCADE,
  workspace_id uuid NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  dataset_type text NOT NULL CHECK (dataset_type IN ('table','collection')),
  schema_name text NOT NULL DEFAULT '',
  dataset_name text NOT NULL CHECK (length(dataset_name) BETWEEN 1 AND 255),
  access_mode text NOT NULL DEFAULT 'read_only' CHECK (access_mode = 'read_only'),
  granted_at timestamptz NOT NULL DEFAULT now(),
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS cloud_database_dataset_grants_unique_idx
  ON cloud_database_dataset_grants(connection_id, user_id, dataset_type, schema_name, dataset_name);
CREATE INDEX IF NOT EXISTS cloud_database_dataset_grants_workspace_idx
  ON cloud_database_dataset_grants(workspace_id, user_id, connection_id, granted_at DESC);

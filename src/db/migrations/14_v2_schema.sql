-- Migration 14: DuraDX v2 schema — path-based step IDs, DAG support, workers, observability, security
--
-- All v2 tables and columns in a single migration for atomic upgrade.

-- 1. Path-based step IDs on operation_outputs
ALTER TABLE %s.operation_outputs ADD COLUMN step_id_text TEXT;
CREATE UNIQUE INDEX idx_operation_outputs_text
    ON %s.operation_outputs (workflow_uuid, step_id_text)
    WHERE step_id_text IS NOT NULL;

-- 2. DAG workflow support on workflow_status
ALTER TABLE %s.workflow_status ADD COLUMN workflow_type TEXT NOT NULL DEFAULT 'sequential';
ALTER TABLE %s.workflow_status ADD COLUMN dag_definition TEXT;
ALTER TABLE %s.workflow_status ADD COLUMN shard_id INTEGER;

-- 3. Worker registry
CREATE TABLE %s.worker_registry (
    worker_id TEXT PRIMARY KEY,
    worker_type TEXT NOT NULL,
    capabilities TEXT NOT NULL DEFAULT '[]',
    last_heartbeat BIGINT NOT NULL DEFAULT (EXTRACT(epoch FROM now())::numeric * 1000)::bigint,
    status TEXT NOT NULL DEFAULT 'active',
    current_load INTEGER NOT NULL DEFAULT 0,
    max_concurrency INTEGER NOT NULL DEFAULT 1,
    metadata TEXT,
    registered_at BIGINT NOT NULL DEFAULT (EXTRACT(epoch FROM now())::numeric * 1000)::bigint
);

-- 4. Step leases
CREATE TABLE %s.step_leases (
    workflow_uuid TEXT NOT NULL,
    step_id TEXT NOT NULL,
    worker_id TEXT NOT NULL,
    leased_at BIGINT NOT NULL DEFAULT (EXTRACT(epoch FROM now())::numeric * 1000)::bigint,
    expires_at BIGINT NOT NULL,
    renewed_at BIGINT,
    status TEXT NOT NULL DEFAULT 'active',
    PRIMARY KEY (workflow_uuid, step_id)
);
CREATE INDEX idx_step_leases_expires ON %s.step_leases (expires_at) WHERE status = 'active';
CREATE INDEX idx_step_leases_worker ON %s.step_leases (worker_id) WHERE status = 'active';

-- 5. Workflow events log (named _log to avoid conflict with existing workflow_events table)
CREATE TABLE %s.workflow_events_log (
    id BIGSERIAL PRIMARY KEY,
    workflow_uuid TEXT NOT NULL,
    event_type TEXT NOT NULL,
    node_id TEXT,
    payload TEXT,
    created_at BIGINT NOT NULL DEFAULT (EXTRACT(epoch FROM now())::numeric * 1000)::bigint
);
CREATE INDEX idx_workflow_events_log_wf ON %s.workflow_events_log (workflow_uuid, created_at);

-- 6. Workflow permissions (RBAC)
CREATE TABLE %s.workflow_permissions (
    workflow_name TEXT NOT NULL,
    principal TEXT NOT NULL,
    permission TEXT NOT NULL,
    created_at BIGINT NOT NULL DEFAULT (EXTRACT(epoch FROM now())::numeric * 1000)::bigint,
    PRIMARY KEY (workflow_name, principal, permission)
);

-- 7. Queue backpressure columns on workflow_status (queue metadata is embedded)
-- Note: queue config is in-memory (QueueRegistry), but we track depth per queue in DB
CREATE TABLE %s.queue_depth (
    queue_name TEXT PRIMARY KEY,
    current_depth INTEGER NOT NULL DEFAULT 0,
    max_depth INTEGER,
    updated_at BIGINT NOT NULL DEFAULT (EXTRACT(epoch FROM now())::numeric * 1000)::bigint
);

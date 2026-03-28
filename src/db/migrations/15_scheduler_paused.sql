-- Migration 15: Add schedule management columns to workflow_schedules
-- Create scheduler_state table if it doesn't exist (Postgres uses workflow_schedules from migration 9)
CREATE TABLE IF NOT EXISTS %s.scheduler_state (
    name        TEXT    NOT NULL PRIMARY KEY,
    cron        TEXT    NOT NULL DEFAULT '',
    workflow    TEXT    NOT NULL DEFAULT '',
    last_run_at BIGINT,
    paused      BOOLEAN NOT NULL DEFAULT false,
    created_at  BIGINT  NOT NULL DEFAULT 0,
    updated_at  BIGINT  NOT NULL DEFAULT 0
);

# Changelog

## v0.4.0 — 2026-03-17

### React Workflow Builder (`@duradx/workflow-builder-react`)
- Full React 18/19 port of the Svelte workflow builder (42 source files)
- Zustand 5 stores, @xyflow/react 12, TypeScript strict — zero errors
- macOS 2026 theme: `--wb-*` CSS variables, light/dark mode, glass morphism (`blur(20px) saturate(1.8)`)
- Auto-layout: BFS DAG layering via button (top-right panel) or Cmd+L
- All nodes use CSS variables — proper dark mode on all components

### React Chatbot Builder (`@duradx/chatbot-builder-react`)
- Visual chatbot flow builder with 15 node types (47 source files)
- Custom nodes: ChatNode (bubble preview), ButtonsNode (per-button handles), IntentNode (diamond), ConditionNode (diamond), AIReplyNode (sparkle glow), EndChatNode (terminal pill)
- Live ChatPreview panel: walks the graph interactively
- AI assistant with chatbot-specific system prompt and 7 tools
- 16 type-specific editors

### Tooling
- Added `duradx-dev` Claude Code skill — full dev reference (Rust backend + SvelteKit console architecture, build, test, deploy)
- Added `duradx-ops` Claude Code skill — ops reference (SSH, PM2, nginx, health checks, troubleshooting playbooks)
- Updated `duradx-builder` skill with React version, store differences, new gotchas
- Skills installed globally (`~/.claude/skills/`) and locally (`.claude/skills/`)

## v0.3.2 — 2026-03-17

### Documentation & Tooling
- Added `docs/workflow-builder.md` — comprehensive builder guide (architecture, step types, flow control, AI, reuse)
- Added `skills/duradx-builder/` — Claude Code skill with architecture map, gotchas, step-type checklist, CSS variables reference
- Updated session summary with final token count (~600K) and all 17 PRs

## v0.3.1 — 2026-03-17

### Flow Control Node UX
- Custom diamond-shape Condition node with dual output handles (green=True, red=False) and expression preview
- Custom Parallel node with fork/join bars, 3 branch handles, Wait All / First Wins toggle
- Custom Loop node with dashed border, spinning ring animation, body/exit/loop-back handles, iteration badge
- Dedicated editors for Parallel (mode toggle) and Loop (condition + max iterations + handle guide)
- Edge handle routing: edges track sourceHandle/targetHandle, auto-label True/False/Loop/Exit/Branch N

### AI Chatbot Fixes
- Switched to OpenAI-compatible provider with `gpt-4o` model
- Enabled strict JSON mode: `strict: true` on all tool schemas, `parallel_tool_calls: false`
- Changed freeform `config` object to `config_json` string for Azure strict schema compliance
- Improved system prompt: explicit config tables, workflow pattern, step-by-step example
- Fixed `structuredClone` crash on Svelte 5 `$state` Proxies — replaced with JSON deep clone

## v0.3.0 — 2026-03-17

### Visual Workflow Builder
- New `/builder` route with full-page drag-and-drop workflow builder using Svelte Flow v1.5
- 13 step types across 4 categories (Core, Flow Control, Integration, Utility)
- Custom glass-panel nodes with color accents, icons, and Apple 2026 aesthetic
- Frosted glass sidebar with tabbed panels: Steps palette, Properties editor, Workflow Settings, AI chat
- 8 type-specific step editors (Activity, HTTP Call, Condition, Wait, Signal, Child Workflow, Transform, Notify) + generic JSON fallback
- Searchable step palette with drag-to-canvas functionality
- Toolbar with New/Import/Export/Download, undo/redo (50-step history), mode switching (select/connect/pan), validation, save
- Pure validation engine: orphan detection, cycle detection, required fields per step type
- Full serialization layer: WorkflowDefinition ↔ BuilderState ↔ Svelte Flow nodes/edges
- Self-contained module (`src/lib/builder/`) with zero DuraDX imports — fully reusable

### AI Workflow Assistant
- Embedded AI chatbot in builder sidebar ("AI" tab) for natural language workflow building
- Tool-use pattern: 7 tools (add_node, connect_nodes, edit_node, delete_node, edit_workflow, validate, get_state) mapped to builderStore
- All AI mutations go through builderStore — undo/redo works on AI-generated changes
- Streaming responses with inline tool call cards (collapsible, showing input/result)
- Provider-agnostic architecture: OpenAI-compatible (default) + Anthropic fallback
- Default provider: OpenAI-compatible endpoint — configurable via settings
- API key management with localStorage persistence and masked display
- Suggestion chips for quick start ("Create an order processing workflow", "Fix validation errors")

### Infrastructure
- Updated deploy script SSH key configuration
- Added `$builder` path alias in svelte.config.js
- Sidebar navigation updated with Builder link (puzzle piece icon)

## v0.2.5 — 2026-03-17

### Schedule management
- Added `GET /schedules` endpoint — lists registered schedules with cron expression, pause state, next run time
- Added `POST /schedules/{name}/pause` — pause a schedule (persisted to DB, survives restart)
- Added `POST /schedules/{name}/resume` — resume a paused schedule
- Added `POST /schedules/{name}/trigger` — manually fire a scheduled workflow on demand
- Added `scheduler_state` table migration (migration 15) with `paused` column
- WorkflowScheduler now supports runtime pause/resume via shared `DashSet`
- Console schedules page rewritten with cron display, next run, pause/resume/trigger controls
- Added `POST /schedules/{name}/cron` — edit cron expression at runtime (hot-swapped, persisted to DB)
- Console inline cron editing with click-to-edit, Enter to save

### Console UI fixes (all pages)
- Dashboard: hide internal health_check workflows from recent list and counts, show Cancelled status card
- Queues: live running/pending counts instead of always "Idle", show ∞ for unlimited global concurrency
- Workers: show executor info (ID, version, queues, schedules) when no distributed workers registered
- Admin: system overview cards (status, executor, workflows, schedules, pending, errors) + failed workflows panel with per-workflow Resume button
- Settings: removed duplicate auto-refresh and recovery trigger, added save feedback ("Saved!"), added About section with server version
- Enhanced `/duradx-healthz` endpoint to return executor_id, version, queues, workflows, schedules count
- Console gracefully degrades if backend doesn't support `GET /schedules`

## v0.2.4 — 2026-03-16

### Best practices documentation
- Added `docs/best-practices/` — comprehensive 7-part guide for building applications with DuraDX
- Covers: project setup, workflow patterns, human-in-the-loop, error handling, testing, queues & scaling, AI workflows
- Includes complete example files: expense approval workflow, ETL pipeline
- Human-in-the-loop guide covers approval gates, multi-approver, timeout escalation, webhook integration

## v0.2.3 — 2026-03-16

### Feature: declarative `approval` step type (human-in-the-loop)
- New `type: approval` step for YAML/JSON workflows — pauses execution and waits for external human approval/rejection
- Configurable `message` (supports expressions), `topic` (channel name), and `timeout_seconds` (default: 7 days)
- Uses durable `recv()` internally — wait survives process restarts
- Sets `awaiting_approval` workflow event while waiting (visible in console)
- Step output includes `status` ("approved"/"rejected"/"timeout"), `response` (full payload), `message`, `topic`
- Added `POST /workflows/{id}/notify` endpoint for sending notifications to `recv()`-based steps (approval, etc.)
- External clients approve/reject via `POST /workflows/{id}/notify` (HTTP) or `client.send()` (Rust)
- Added `ApprovalStepConfig` to declarative definition types
- Updated declarative-workflows.md with full Approval step reference and examples
- Updated patterns.md with declarative Human-in-the-Loop example

## v0.2.2 — 2026-03-16

### Workflow metadata: meaningful names + user tracking
- `RunInlineRequest` now accepts `authenticated_user` and `application_id` fields
- Both fields are persisted in `workflow_status` table and queryable via list workflows API
- Enables filtering workflows by user and application type in the console

## v0.2.1 — 2026-03-16

### Console UX improvements and workflow/queue control
- Added Resume button to workflow detail page for CANCELLED/ERROR workflows
- Added "Run Workflow" button and modal for inline declarative workflow execution with status polling
- Added queue control actions: Cancel All, Resume Failed, Drain on queue detail page
- Improved Fork modal with step completion status labels and help text
- Fixed CSS @import order warning (Google Fonts before Tailwind)
- Removed mock queue data fallback — queues page now shows proper error state when disconnected
- Fixed Svelte `state_referenced_locally` warning in settings store

## v0.2.0 — 2026-03-15

### DAG graph view in console
- Backend records `__dag_meta__` checkpoint step with node dependency info during DAG execution
- State endpoint returns `dag_nodes` array (id + depends_on) for DAG workflows
- Console Graph tab uses dependency-based topological layout for DAG workflows
- Sequential workflows keep existing time-based parallel detection (no regression)
- Detail panel shows Node ID for DAG steps
- Internal `__dag_meta__` step filtered from display and progress counts

### Production documentation
- Added `docs/patterns.md` — comprehensive patterns & recipes guide (saga, fan-out, approval gates, ETL, retry strategies, multi-tenant queues, graceful shutdown, version migration)
- Added `docs/operations.md` — production operations guide (monitoring, scaling, DR, troubleshooting, runbooks, security checklist, backup strategies)
- Version bumped to 0.2.0

## v2.1.0 — 2026-03-15

### Unified declarative + DAG workflow engine
- `WorkflowDefinition` now supports `type: dag` with `nodes` and `depends_on` for DAG workflows in YAML/JSON
- `DeclarativeWorkflowEngine::register_workflow` automatically routes to sequential or DAG execution based on the `type` field
- Added `NodeDefinition` struct for declarative DAG node definitions (id, type, config, depends_on, on_failure, timeout_ms, retry)
- Added `max_parallel` field to `WorkflowDefinition` for DAG concurrency control (default: 64)
- Added `convert_nodes_to_dag_workflow` conversion function reusing existing `DagWorkflow`/`DagNode` types
- DAG validation (cycle detection, missing deps, duplicate IDs) reuses `DagWorkflow::validate()` — no duplication
- `POST /workflow/run` now accepts DAG definitions inline (same endpoint, auto-detected from `type` field)
- `duradx workflow validate --file` and `duradx workflow run --file` work with DAG YAML/JSON files
- All existing APIs unchanged — fully backward compatible

### Documentation overhaul
- Rewrote README.md — cleaner structure, both quickstart modes (Rust + YAML), unified feature descriptions
- Fixed all stale "DBOS" references across docs to "DuraDX"
- Fixed all PostgreSQL-specific language in generic contexts to "database"/"system database"
- Fixed incorrect database name references in deployment docs
- Fixed "React SPA" → "SvelteKit SPA" in ai-integration-guide
- Updated declarative-workflows.md with DAG section, node definition table, YAML example
- Updated dag-workflows.md with YAML/JSON declarative approach alongside Rust API
- Updated workflows.md register_dag_workflow example to show correct DagWorkflow struct API
- Updated ai-integration-guide.md with DAG YAML section
- Removed non-existent `expand` step type from docs (it's a DAG feature, not a declarative handler)
- Added DAG Workflows, Workers, Security, Observability to README docs table
- Expanded project structure in README and docs/README with all sub-modules

## v2.0.4 — 2026-03-16

### Feature: hide internal workflows by default
- Added `exclude_queue_names` filter to `ListWorkflowsInput` and all API request types (admin, conductor)
- Added `add_where_not_any_str` SQL builder method (`NOT (col = ANY($N))`)
- Console workflows page now hides `_duradx_internal` queue workflows by default
- "Hide internal" checkbox in filter bar — checked by default, persists through filter reset
- Client-side fallback filtering for backwards compatibility with older backends
- Agent workflows are now immediately visible instead of buried under health_check spam

## v2.0.3 — 2026-03-15

### Console: fill gaps and fixes
- Added `POST /workflows/{id}/send` backend endpoint for sending events to running workflows
- Added Streams tab to workflow detail — displays step output stream entries with JsonViewer
- Added inline workflow runner service methods (`runInline`, `getInlineRunStatus`)
- Added Deactivate Executor panel to admin page with confirmation dialog
- Rewrote schedules page — shows actual scheduled runs grouped by workflow name
- Consolidated duplicate admin/health services — removed duplicates from health.ts

### Console: simplify review cleanup
- Removed dead `formatEventTime` and `parsePayload` functions
- Replaced `formatRelativeTime` with existing Timestamp component
- Fixed `$derived(() => ...)` to `$derived.by(() => ...)` for progressBarColor
- Moved state fetch into Promise.all (parallel instead of sequential)
- Reset stale streams/events data on workflow navigation and during silent polls
- Added `encodeURIComponent` to events and state service URLs
- Fixed poll timer stacking on manual refresh
- Removed orphaned RecoveryRequest/RecoveryResponse types
- Typed InlineRunStatus response interface
- Fixed DuradxError::Initialization misuse to DuradxError::Internal
- Added schedules `load_input: false, load_output: false` to reduce payload

### Deploy and docs
- Added `quick-deploy-duradx.sh` to repo (env var config, no hardcoded credentials)
- Updated AGENTS.md with v2 architecture, modules, types, endpoints, tables

## v2.0.2 — 2026-03-15

### Deploy: nginx /api/ prefix fix
- Fixed critical nginx routing conflict where SPA routes (`/workflows`, `/queues`, `/workers`) collided with backend API endpoints
- All API calls now routed through `/api/` prefix — nginx strips prefix before proxying to backend
- Console built with configurable `VITE_API_ENDPOINT`
- Updated deploy script health checks and verify URLs to use `/api/` prefix
- Fixed ecosystem.config.cjs database URL
- Updated deployment.md verify section

## v2.0.1 — 2026-03-15

### Console: v2 backend integration
- Progress bar showing step completion (percentage, counts) for running/DAG workflows
- Workflow type badge (sequential / dag) in detail header
- Events tab with chronological event log (type badges, timestamps, node IDs, expandable payloads)
- Step ID text display for DAG nodes in step detail panel
- Workers page — real worker data from `GET /workers` endpoint
- Worker type, status badges (active/draining/dead), capability tags, utilization bar
- New services: workers, events, state query, step streams
- New API types: WorkflowStateResponse, ProgressInfo, WorkerInfo, WorkflowEvent
- Added `step_id_text` to StepResponse and Step types
- Updated docs/console.md with new pages, tabs, API endpoints, source layout

## v2.0.0 — 2026-03-15

DuraDX v2: AI-native workflow engine. 59 files changed, +5205 lines. 222 tests pass.

### DAG workflow engine
- `DagWorkflow` / `DagNode` types with topological scheduling via Kahn's algorithm
- Bounded parallelism via workflow-level semaphore (default: 64)
- Per-node failure policies: `FailFast` (cancel siblings) or `Continue` (partial results)
- Cycle detection, duplicate ID check, missing dependency validation at registration
- `ctx.register_dag_workflow(dag, max_retries)` Rust API
- Declarative YAML: `type: dag` with `nodes` array and `deps` dependencies
- Shared `build_graph()` method eliminates duplicated graph traversal

### Dynamic step expansion
- `wf_ctx.expand_steps(base, steps, config, handler)` for fan-out patterns
- Replay-safe: expansion suffix list checkpointed as a durable step
- Bounded concurrency via `ExpansionConfig.max_concurrency`

### AI step primitives
- `llm` declarative step handler — OpenAI, Anthropic, Ollama, custom endpoints
- Configurable: provider, model, messages, temperature, max_tokens, response_format
- `tool` declarative step handler — shell commands with timeout, HTTP delegation
- Shell execution gated with warning log

### Sub-workflow enhancements
- `SubWorkflowConfig` with independent timeout, retry, queue routing
- `wf_ctx.run_subworkflow(name, config)` convenience API
- Cancellation propagation: cancelling a parent recursively cancels all children (concurrent via `join_all`)
- Declarative workflow step: added `timeout_ms` and `queue` fields

### State query API
- `GET /workflows/{id}/state` — structured progress with `ProgressInfo`
- Fields: total_steps, completed, running, pending, failed, percentage, elapsed_ms

### Step output streaming
- `StepOutputStream` struct with `append()` and `close()` methods
- `wf_ctx.step_stream(step_name)` — creates scoped stream with key `{wf_id}:{step}:output`
- `GET /workflows/{id}/streams/{key}` admin endpoint

### Distributed workers
- `worker_registry` table — register, heartbeat, deregister, list workers
- `step_leases` table — acquire, renew, release, expire leases
- `WorkerConfig` with worker_type, capabilities, max_concurrency, heartbeat/lease durations
- `GET /workers` admin endpoint

### Observability
- `workflow_events_log` table — append-only event log for workflow state transitions
- `record_workflow_event()` / `list_workflow_events()` DB operations
- `GET /workflows/{id}/events` admin endpoint with limit/offset

### Security
- `ApiAuth::BearerToken` — bearer token authentication middleware for admin API
- `workflow_permissions` table — RBAC with set/check/list/delete operations
- `api_auth` config field on `Config`

### Scalability
- Queue backpressure: `with_max_depth(n)` on `WorkflowQueue`
- `QueueFull` error variant when queue exceeds max depth
- `queue_depth` table for tracking per-queue depth
- Sharding config: `shard_count` and `shard_id` fields on `Config`

### Infrastructure
- Migration 14: single migration with all v2 schema (8 new tables/columns)
- Path-based step IDs: `step_id_text` column on `operation_outputs` for DAG/dynamic workflows
- Dual ID support: text-based lookups coexist with integer counter, fully backward compatible
- `workflow_type`, `dag_definition`, `shard_id` columns on `workflow_status`

### New modules
- `src/dag/` — mod, scheduler, expand
- `src/worker/` — mod, registry, lease
- `src/security/` — mod, auth, rbac
- `src/observability/` — mod, events

### Documentation
- 4 new docs: dag-workflows, workers, security, observability
- 10 existing docs updated with v2 content
- ideas-v2.md — full v2 spec document

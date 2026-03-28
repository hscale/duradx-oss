# DuraDX Console

Web UI for monitoring and managing DuraDX durable workflow applications.

## Overview

DuraDX Console is a fully static SvelteKit application that connects directly to the DuraDX admin server API from the browser. It provides real-time visibility into workflow executions, step-level detail, queue state, schedules, and administrative controls.

No server-side component is required. The build output is plain HTML/JS/CSS that can be served from any static file host (nginx, caddy, S3, Cloudflare Pages, etc.).

## Quick Start

```sh
cd duradx-console
pnpm install
pnpm dev        # dev server at http://localhost:5173
```

The dev server proxies API calls to `http://localhost:3001` by default. Your DuraDX application must be running with the admin server enabled (default port 3001).

To build for production:

```sh
pnpm build      # output written to build/
pnpm preview    # preview the production build locally
```

## Configuration

### Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `VITE_API_ENDPOINT` | `http://localhost:3001` | DuraDX admin server base URL (production: `https://your-domain.example.com/api`) |

Set `VITE_API_ENDPOINT` at build time to bake in the backend URL into both `DEFAULT_SETTINGS` and the API client's initial `baseUrl`. For production, always use the `/api` suffix (`https://localhost:3001/api`) — all API paths are scoped under `/api/` so nginx can cleanly separate them from SPA routes. Omitting this env var falls back to `http://localhost:3001`, causing all API calls to fail until the user manually saves the endpoint via Settings. The endpoint can also be overridden at runtime via **Settings > API Endpoint** without rebuilding.

### DuraDX Backend Requirements

The console calls the admin server API directly from the browser. The admin server must be reachable from the browser's origin. DuraDX allows all CORS origins by default, so no additional configuration is needed for cross-origin deployments.

Enable the admin server in your DuraDX config:

```rust
let mut config = Config::new("my-app", database_url);
config.admin_server_port = 3001;  // default, explicit here for clarity
```

## Pages

### Dashboard (`/`)

Overview of the system at a glance:

- Workflow status counts: Pending, Enqueued, Running, Success, Error, Cancelled
- Recent workflow executions with status badges and relative timestamps
- System health indicator showing live connectivity to the backend

The dashboard auto-refreshes at the interval configured in Settings (default: 10 seconds).

### Workflows (`/workflows`)

Full paginated list of all workflow executions.

**Filters:**

- Status (multi-select: Pending, Enqueued, Running, Success, Error, Cancelled)
- Workflow name (exact or partial match)
- Executor ID (filter by the executor that ran the workflow)
- Date range (created-at window with date/time pickers)

**Bulk actions:**

Select one or more workflows using the checkbox column, then use the bulk action bar to:

- Cancel all selected (only applies to cancellable statuses)
- Resume all selected (only applies to resumable statuses)

**Command palette:**

Press `Cmd+K` (macOS) or `Ctrl+K` (Linux/Windows) from anywhere in the console to open the command palette. Type a workflow name or ID to jump directly to a workflow.

### Workflow Detail (`/workflows/:id`)

Deep inspection of a single workflow execution.

**Header** shows:

- Workflow name and status badge
- Workflow ID with one-click copy
- Created, started, and last-updated timestamps
- Action buttons (context-sensitive based on status):
  - **Cancel** — available for Running, Pending, Enqueued
  - **Send Event** — available for Running and Pending workflows
  - **Retry** — available for Error workflows (opens Fork modal)

**Progress bar** (v2):

- Thin horizontal bar showing step completion progress (colored by status)
- Text: "4/8 steps completed (50%)"
- Workflow type badge: "sequential" or "dag"
- Visible while workflow is running or for DAG workflows

**Step views (tabs):**

| Tab | Description |
|-----|-------------|
| Compact | Vertical step list — status dot, name, duration, collapsible output and error |
| Timeline | Horizontal Gantt chart — all steps on a shared time axis, width proportional to duration |
| Graph | SVG graph visualization — dependency-based layout for DAG workflows, time-based for sequential |
| Events | Chronological event log — event type badges, timestamps, optional node_id and JSON payload |
| Raw JSON | Full workflow response as formatted JSON |

**Events tab** (v2):

Displays the workflow event log from `GET /workflows/:id/events`. Each event shows:

- Relative timestamp
- Event type as a colored badge (workflow_started, step_completed, node_failed, etc.)
- Node ID (for DAG node events)
- Expandable JSON payload

**Step ID text** (v2):

For DAG workflow steps, the step detail panel shows the path-based node ID (e.g. `Node: generate_backend`) when `step_id_text` is present.

**Graph tab details:**

The graph tab renders the workflow execution as a visual graph. It uses two layout modes:

- **DAG workflows**: Nodes are arranged by topological depth computed from `dag_nodes` dependency data returned by the state endpoint. Edges follow actual `depends_on` relationships. Root nodes (no dependencies) appear in the first row after the start node; leaf nodes (no dependents) connect to the end node.
- **Sequential workflows**: Nodes are arranged by execution order. Parallel steps are detected by overlapping timestamps (`startedAt`/`completedAt`) and placed side-by-side in the same row.

Common to both modes:

- Each step is a rectangular node with a status-colored border (green = success, red = failed, yellow = retrying, gray = pending, blue = running)
- Running and retrying nodes have an animated pulsing ring
- Bezier curve arrows connect nodes top-to-bottom
- Each node shows: step name, status label, duration (e.g. `Success · 1.2s`), and a `#id` badge
- Steps that spawned a child workflow show a "child workflow" badge
- Click any node to open a detail panel on the right showing: step name, ID, node ID (for DAG), status, duration, start/end timestamps, output (pretty-printed JSON), error text, and a link to the child workflow if present
- Click the start/end nodes to see workflow-level metadata

**Fork modal (Retry):**

When a workflow has errored, clicking Retry opens the Fork modal. Select any completed step as the replay starting point — the fork creates a new workflow execution with all outputs up to that step pre-populated, so duradx skips re-executing those steps and resumes from the chosen point.

**Send Event modal:**

For Running or Pending workflows, clicking Send Event opens a modal to deliver a named event. Provide:

- **Key** — the event name the workflow is waiting on (must match the `get_event` key in the workflow code)
- **Payload** — optional JSON value to deliver with the event

This feature requires a `/workflows/:id/send` endpoint on the admin server (not yet implemented in the backend).

### Workers (`/workers`)

Displays registered distributed workers from `GET /workers`.

**Summary cards:**

- Total Workers — count of all registered workers
- Active Workers — count with status "active"
- Total Capacity — sum of all workers' max_concurrency

**Worker list:**

Each worker card shows:

- Worker ID and type
- Status badge (active = green, draining = yellow, dead = red)
- Capabilities as tag pills (parsed from JSON array)
- Utilization bar: current_load / max_concurrency
- Last heartbeat as relative time

The page polls every 5 seconds while any workers are active.

### Queues (`/queues`)

Lists all registered queues with their configuration:

- Concurrency limit
- Rate limit (operations per second)
- Current worker count
- Recent workflow activity

Click a queue name to open the queue detail page showing recent executions on that queue.

### Schedules (`/schedules`)

Lists all cron-scheduled workflows. Schedules are read from the `_duradx_internal` queue — the queue DuraDX's scheduler uses internally to fire recurring workflows.

Each entry shows:

- Workflow name
- Cron expression (e.g. `0 * * * *`)
- Total run count
- Last run time (relative)
- Estimated next run time (calculated client-side from the cron expression)

### Admin (`/admin`)

Administrative operations for operators:

**Recovery** — trigger workflow recovery for one or more executor IDs. DuraDX normally runs recovery at startup, but this panel lets you trigger it on demand (e.g. after a crash where the process did not restart automatically).

**Global Timeout** — cancel all workflows that started before a specified cutoff timestamp. Useful for cleaning up stuck executions from a previous deployment.

**Garbage Collect** — trigger system-level cleanup of expired data.

### Settings (`/settings`)

| Setting | Options | Description |
|---------|---------|-------------|
| Theme | Light / Dark / System | UI color scheme, persisted to localStorage |
| API Endpoint | Any URL | Override the DuraDX admin server URL at runtime |
| Refresh Interval | 5s / 10s / 30s / Off | Auto-refresh polling cadence |
| Page Size | 10 / 25 / 50 / 100 | Default pagination page size for workflow list |

## Dark Mode

The sidebar has a sun/moon toggle button. Theme state is managed by `settingsStore`, which applies the `.dark` class to the `<html>` element. TailwindCSS v4 `@variant dark` drives all `dark:` utility classes. The selected theme is persisted to localStorage and re-applied on page load.

## API Reference

The console uses the following DuraDX admin server endpoints:

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/duradx-healthz` | Health check and connection status |
| GET | `/duradx-workflow-queues-metadata` | Registered queue metadata |
| POST | `/duradx-workflow-recovery` | Trigger workflow recovery |
| POST | `/duradx-global-timeout` | Cancel workflows before a cutoff timestamp |
| POST | `/duradx-garbage-collect` | Garbage collect |
| POST | `/workflows` | List and filter workflows (paginated) |
| GET | `/workflows/:id` | Single workflow detail |
| GET | `/workflows/:id/steps` | Steps for a workflow |
| POST | `/workflows/:id/cancel` | Cancel a workflow |
| POST | `/workflows/:id/resume` | Resume a paused workflow |
| POST | `/workflows/:id/fork` | Fork (replay) a workflow from a step |
| GET | `/workflows/:id/state` | Workflow state with progress info (v2) |
| GET | `/workflows/:id/events` | Workflow event log (v2) |
| GET | `/workflows/:id/streams/:key` | Step output stream entries (v2) |
| GET | `/workers` | List registered distributed workers (v2) |
| POST | `/workflows/:id/send` | Send a named event to a workflow |

All requests include an `Accept: application/json` header. The base URL is read from `VITE_API_ENDPOINT` at build time (baked into `client.ts` initial `baseUrl` and `DEFAULT_SETTINGS.apiEndpoint`) and can be overridden at runtime via Settings. In production the base URL is `https://your-domain.example.com/api` — nginx strips the `/api/` prefix before forwarding to the backend, so backend routes remain unchanged.

## Source Layout

```
duradx-console/
  src/
    routes/
      +layout.svelte            Root layout: sidebar, header, command palette wiring
      +error.svelte             Global error page (404 vs 5xx, with Back/Retry)
      +page.svelte              Dashboard
      workflows/
        +page.svelte            Workflow list with filters, bulk actions, pagination
        [id]/
          +page.ts              SvelteKit load function — throws 404 for missing workflows
          +page.svelte          Workflow detail: header, tabs, modals
      queues/
        +page.svelte            Queue list
        [name]/+page.svelte     Queue detail
      schedules/+page.svelte    Scheduled workflows
      workers/+page.svelte      Workers (stub for future)
      admin/+page.svelte        Admin operations
      settings/+page.svelte     App settings
    lib/
      components/
        layout/
          Sidebar.svelte        Navigation, dark mode toggle, collapse
          Header.svelte         Top bar with health indicator and breadcrumb
          ToastContainer.svelte Toast notification renderer
        common/
          Breadcrumb.svelte     Hierarchical page path
          CommandPalette.svelte Cmd+K search modal
          EmptyState.svelte     Reusable empty state with icon, title, description, action
          StatusBadge.svelte    Colored status pill (Pending/Running/Success/Error/...)
          Timestamp.svelte      Date display with relative/absolute/full modes and live tick
          Pagination.svelte     Page controls
          JsonViewer.svelte     Collapsible JSON tree
        dashboard/
          QuickStats.svelte     Status count cards
          StatusCounts.svelte   Status bar chart
          RecentWorkflows.svelte Recent activity list
        workflow/
          WorkflowTable.svelte  Sortable table with checkbox column
          WorkflowRow.svelte    Single workflow row
          WorkflowFilters.svelte Status, name, executor, date range filters
          WorkflowHeader.svelte Workflow title, timestamps, action buttons
          WorkflowGraph.svelte  SVG DAG graph visualization
          StepTimeline.svelte   Vertical compact step list
          TimelineView.svelte   Horizontal Gantt timeline
          BulkActions.svelte    Bulk cancel/resume action bar
          ForkModal.svelte      Fork (replay) workflow modal
          SendEventModal.svelte Send named event to a running workflow
        queue/
          QueueCard.svelte      Queue summary card
          QueueTable.svelte     Queue list table
        schedule/
          ScheduleTable.svelte  Schedule list grouped by workflow name
          ScheduleRow.svelte    Single schedule entry row
        admin/
          RecoveryPanel.svelte       Trigger recovery panel
          GlobalTimeoutPanel.svelte  Global timeout panel
          GarbageCollectPanel.svelte Garbage collect panel
      holocene/               Base UI primitives (Button, Card, Badge, Modal, Table,
                              Input, Select, Skeleton, Tooltip, CopyButton, CodeBlock,
                              JsonViewer, DateRangePicker, Drawer, Pagination)
      services/
        workflow.ts           Workflow list, detail, steps, streams, cancel, resume, fork
        workers.ts            Worker list from GET /workers (v2)
        events.ts             Workflow event log from GET /workflows/:id/events (v2)
        state.ts              Workflow state/progress from GET /workflows/:id/state (v2)
        admin.ts              Recovery, global timeout, garbage collect
        health.ts             Health check and connection polling
        queue.ts              Queue metadata fetch
      stores/
        settings.svelte.ts    Theme, API URL, refresh interval, page size (localStorage)
        toast.svelte.ts       Toast notification queue
      api/
        client.ts             Typed fetch wrapper: base URL injection, error normalization, ApiError
      types/
        workflow.ts           Workflow, Step, WorkflowStatus types and response parsers
        queue.ts              QueueMetadata type
        common.ts             Shared utility types
      utilities/
        cron.ts               parseNextRun (next cron trigger), formatCron (human-readable)
        clipboard.ts          navigator.clipboard wrapper with fallback
```

## Tech Stack

| Layer | Choice |
|-------|--------|
| Framework | SvelteKit 5 + Svelte 5 runes |
| Styling | TailwindCSS 4 (`@variant dark` for dark mode) |
| Language | TypeScript (strict) |
| Build output | Static site via `@sveltejs/adapter-static` |
| Build tool | Vite 7 |
| Package manager | pnpm |
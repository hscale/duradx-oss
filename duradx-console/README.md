# DuraDX Console

Web UI for monitoring and managing DuraDX durable workflow applications.

Built with SvelteKit 5, Svelte 5 runes, TailwindCSS 4, TypeScript strict mode. Produces a fully static site — no SSR in production.

## Prerequisites

- Node.js 20+
- pnpm 9+
- A running DuraDX application with the admin server enabled (default port 3001)

## Setup

```sh
pnpm install
```

## Development

```sh
pnpm dev
```

Opens at http://localhost:5173. API requests are proxied to `http://localhost:3001` by default.

To connect to a different backend:

```sh
VITE_API_URL=http://your-duradx-host:3001 pnpm dev
```

Or update the endpoint at runtime via **Settings > API Endpoint**.

## Production Build

```sh
pnpm build
```

Output written to `build/`. Serve with any static file server:

```sh
pnpm preview          # local preview
npx serve build       # or any static server
```

## Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `VITE_API_URL` | `http://localhost:3001` | DuraDX admin server base URL (build-time or runtime via Settings) |

## Features

### Dashboard

- Live workflow status counts: Pending, Enqueued, Running, Success, Error, Cancelled
- Recent workflows with status badges and relative timestamps
- System health indicator (green/red dot in sidebar)

### Workflows

- List all workflows with server-side pagination
- Filter by status, workflow name, executor ID, and date range
- Bulk actions: cancel or resume multiple selected workflows at once
- Command palette (Cmd+K / Ctrl+K) — search workflows by name or ID from anywhere

### Workflow Detail

Four tabs for inspecting a workflow execution:

- **Compact** — vertical step list with status dots, duration, and collapsible output/error
- **Timeline** — horizontal Gantt chart showing all steps on a shared time axis
- **Graph** — SVG DAG visualization: steps as nodes, arrows showing execution order, parallel steps detected automatically and laid out side-by-side; click any node to open a detail panel with timestamps, output, error, and child workflow links
- **Raw JSON** — full workflow response as formatted JSON

Actions available on the detail page:

- **Cancel** — cancel a running or pending workflow
- **Send Event** — send a named event with optional JSON payload to a running workflow
- **Retry** — opens the Fork modal to replay from any completed step

### Schedules

- Lists all cron-scheduled workflows grouped by workflow name
- Shows cron expression, total run count, last run time, and estimated next run
- Reads from the `_duradx_internal` queue (the scheduler's native queue)

### Queues

- Registered queues with concurrency limit, rate limit, and worker count
- Per-queue detail page with recent workflow history

### Admin

- **Recovery** — trigger workflow recovery for one or more executor IDs
- **Global Timeout** — cancel all workflows started before a given cutoff timestamp
- **Garbage Collect** — trigger system cleanup

### Settings

- **Theme** — light, dark, or system (persisted to localStorage)
- **API Endpoint** — override the backend URL without rebuilding
- **Refresh Interval** — auto-refresh polling cadence (0 = disabled)
- **Page Size** — default pagination page size

## Dark Mode

The sidebar has a sun/moon toggle. Theme state is managed by `settingsStore` which applies the `.dark` class to `<html>`. TailwindCSS v4 `@variant dark` drives all `dark:` utilities. The selected theme is persisted to localStorage.

## API Endpoints Used

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/duradx-healthz` | Health check and connection status |
| GET | `/duradx-workflow-queues-metadata` | Registered queue list |
| POST | `/duradx-workflow-recovery` | Trigger workflow recovery |
| POST | `/duradx-global-timeout` | Cancel workflows before a cutoff time |
| POST | `/duradx-garbage-collect` | Garbage collect |
| POST | `/workflows` | List and filter workflows (with pagination) |
| GET | `/workflows/:id` | Workflow detail |
| GET | `/workflows/:id/steps` | Workflow steps |
| POST | `/workflows/:id/cancel` | Cancel a workflow |
| POST | `/workflows/:id/resume` | Resume a workflow |
| POST | `/workflows/:id/fork` | Fork (replay) a workflow from a step |
| POST | `/workflows/:id/send` | Send a named event to a workflow |

## Source Layout

```
src/
  routes/
    +layout.svelte          Root layout: sidebar, header, command palette
    +error.svelte           Global error page (404 / 5xx)
    +page.svelte            Dashboard
    workflows/
      +page.svelte          Workflow list with filters and bulk actions
      [id]/
        +page.ts            SvelteKit load — throws 404 for missing workflows
        +page.svelte        Workflow detail: header, graph/timeline/compact tabs
    queues/
      +page.svelte          Queue list
      [name]/+page.svelte   Queue detail
    schedules/+page.svelte  Scheduled workflows
    workers/+page.svelte    Workers (stub)
    admin/+page.svelte      Admin operations
    settings/+page.svelte   App settings
  lib/
    components/
      layout/               Sidebar, Header, ToastContainer
      common/               Breadcrumb, CommandPalette, EmptyState, StatusBadge, Timestamp, Pagination, JsonViewer
      dashboard/            QuickStats, StatusCounts, RecentWorkflows
      workflow/             WorkflowTable, WorkflowRow, WorkflowFilters, WorkflowHeader,
                            WorkflowGraph, StepTimeline, TimelineView,
                            BulkActions, ForkModal, SendEventModal
      queue/                QueueCard, QueueTable
      schedule/             ScheduleTable, ScheduleRow
      admin/                RecoveryPanel, GlobalTimeoutPanel, GarbageCollectPanel
    holocene/               Base UI primitives: Button, Card, Badge, Modal, Table,
                            Input, Select, Skeleton, Tooltip, CopyButton, CodeBlock,
                            JsonViewer, DateRangePicker, Drawer, Pagination
    services/               workflow.ts, queue.ts, health.ts, admin.ts
    stores/                 settings.svelte.ts, toast.svelte.ts
    api/                    client.ts (typed fetch wrapper with base URL and error handling)
    types/                  workflow.ts, queue.ts, common.ts
    utilities/              cron.ts, clipboard.ts
```

## Tech Stack

| Layer | Choice |
|-------|--------|
| Framework | SvelteKit 5 + Svelte 5 runes |
| Styling | TailwindCSS 4 (`@variant dark` for dark mode) |
| Language | TypeScript (strict) |
| Build | Vite 7 + `@sveltejs/adapter-static` |
| Package manager | pnpm |
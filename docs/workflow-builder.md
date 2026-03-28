# Workflow Builder

Visual drag-and-drop workflow builder for DuraDX. Create, edit, and validate durable workflows through a canvas-based UI with an optional AI assistant.

## Overview

The Workflow Builder is a self-contained Svelte 5 module (`src/lib/builder/`) that provides:

- **Visual canvas** — Drag-and-drop node graph powered by Svelte Flow
- **13 step types** — Activity, HTTP Call, Condition, Parallel, Loop, Wait, Signal, Timer, Child Workflow, Compensation, Transform, Validate, Notify
- **Custom flow control nodes** — Diamond-shaped Condition with True/False handles, fork/join Parallel with branch handles, dashed-border Loop with body/exit/loop-back handles
- **Property editors** — Type-specific configuration panels for each step type
- **Validation engine** — Detects orphan nodes, cycles, missing required fields
- **Undo/redo** — 50-step history stack
- **Import/Export** — JSON serialization, file download, file import
- **AI assistant** — Natural language workflow building via tool-use (optional)

## Quick Start

Navigate to `/builder` in the DuraDX Console, or embed the builder in your own app:

```svelte
<script>
  import BuilderCanvas from '$lib/builder/canvas/BuilderCanvas.svelte';
  import BuilderToolbar from '$lib/builder/toolbar/BuilderToolbar.svelte';
  import NodePalette from '$lib/builder/panels/NodePalette.svelte';
  import PropertyPanel from '$lib/builder/panels/PropertyPanel.svelte';
  import { builderStore } from '$lib/builder/store/builder-store.svelte';
</script>

<BuilderToolbar />
<div style="display: flex; height: 100vh;">
  <aside style="width: 320px;"><NodePalette /></aside>
  <main style="flex: 1;"><BuilderCanvas /></main>
  <aside style="width: 320px;"><PropertyPanel /></aside>
</div>
```

## Architecture

```
src/lib/builder/                ← Self-contained, zero DuraDX imports
├── index.ts                    ← Public API (types + stores + serialization)
├── types.ts                    ← WorkflowDefinition, BuilderNode, BuilderEdge, etc.
├── constants.ts                ← Step type registry (icons, colors, defaults)
│
├── store/
│   ├── builder-store.svelte.ts ← Main state: nodes, edges, selection, mode
│   ├── history-store.svelte.ts ← Undo/redo (50-entry stack)
│   ├── validation-store.svelte.ts ← Validation issues
│   └── chat-store.svelte.ts    ← AI chat messages, API key, streaming state
│
├── serialization/
│   ├── serializer.ts           ← BuilderState → WorkflowDefinition
│   ├── deserializer.ts         ← WorkflowDefinition → BuilderState
│   └── flow-adapter.ts         ← BuilderState ↔ Svelte Flow nodes/edges
│
├── canvas/
│   └── BuilderCanvas.svelte    ← Svelte Flow wrapper (drag-drop, keyboard, minimap)
│
├── nodes/
│   ├── BuilderNode.svelte      ← Default glass-panel node (Activity, HTTP, etc.)
│   ├── ConditionNode.svelte    ← Diamond shape, dual True/False outputs
│   ├── ParallelNode.svelte     ← Fork/join bars, 3 branch outputs
│   └── LoopNode.svelte         ← Dashed border, body/exit/loop-back handles
│
├── edges/
│   ├── DefaultEdge.svelte      ← Solid bezier edge with optional label
│   └── ConditionalEdge.svelte  ← Dashed animated edge for branches
│
├── panels/
│   ├── NodePalette.svelte      ← Searchable step palette (drag to canvas)
│   ├── PropertyPanel.svelte    ← Selected node editor (type-specific)
│   ├── WorkflowMetaPanel.svelte ← Workflow name, queue, retry, stats
│   ├── AIChatPanel.svelte      ← AI chat UI with streaming + tool cards
│   ├── APIKeySetup.svelte      ← API key entry and management
│   └── ToolCallCard.svelte     ← Inline tool execution display
│
├── editors/                    ← Step-type-specific config editors
│   ├── ActivityEditor.svelte
│   ├── HttpCallEditor.svelte
│   ├── ConditionEditor.svelte
│   ├── ParallelEditor.svelte
│   ├── LoopEditor.svelte
│   ├── WaitEditor.svelte
│   ├── SignalEditor.svelte
│   ├── ChildWorkflowEditor.svelte
│   ├── TransformEditor.svelte
│   ├── NotifyEditor.svelte
│   └── GenericEditor.svelte    ← JSON fallback for any type
│
├── toolbar/
│   └── BuilderToolbar.svelte   ← New/Import/Export, undo/redo, mode switch, validate, save
│
├── validation/
│   └── rules.ts                ← Pure validation functions
│
└── ai/
    ├── types.ts                ← ChatMessage, StreamEvent, AgentConfig
    ├── agent.ts                ← Conversation loop (message → API → tools → response)
    ├── provider.ts             ← OpenAI + Anthropic streaming providers
    ├── tools.ts                ← 7 tools mapped to builderStore methods
    └── prompts.ts              ← System prompt with workflow domain knowledge
```

## Step Types

| Type | Category | Node Shape | Description |
|------|----------|-----------|-------------|
| `activity` | Core | Rectangle | Execute a function/task |
| `httpCall` | Integration | Rectangle | Make an HTTP request |
| `condition` | Flow | Diamond | Branch on true/false expression |
| `parallel` | Flow | Fork/Join | Execute branches in parallel |
| `loop` | Flow | Dashed | Repeat while condition is true |
| `wait` | Utility | Rectangle | Pause for ISO 8601 duration |
| `signal` | Integration | Rectangle | Send or receive a signal |
| `timer` | Utility | Rectangle | Cron schedule or delay |
| `childWorkflow` | Core | Rectangle | Spawn a child workflow |
| `compensation` | Core | Rectangle | Rollback/undo step |
| `transform` | Utility | Rectangle | Transform data between steps |
| `validate` | Utility | Rectangle | Validate against JSON schema |
| `notify` | Integration | Rectangle | Send email/slack/webhook |

## Flow Control Nodes

### Condition (Diamond)

Diamond-shaped node with dual output handles:

- **Top handle** — input (target)
- **Bottom-left handle** (green) — True branch
- **Bottom-right handle** (red) — False branch

When you connect from a handle, the edge is automatically labeled "True" or "False".

**Config:** `{ expression: "result.status === 'approved'" }`

### Parallel (Fork/Join)

Wide node with visual fork/join bars and 3 branch output handles:

- **Top handle** — input
- **3 bottom handles** — Branch 1, Branch 2, Branch 3

**Config:** `{ branches: [], waitAll: true }`

`waitAll: true` waits for all branches; `false` continues when first completes.

### Loop (Dashed Border)

Dashed-border node with loop-back indicator:

- **Top handle** — input
- **Bottom-left** (orange) — Loop body (connect to first step in loop)
- **Bottom-right** (green) — Exit (connect to step after loop)
- **Left handle** — Loop-back (connect from last step in loop body)

**Config:** `{ condition: "items.length > 0", maxIterations: 100 }`

## Data Flow

```
WorkflowDefinition (JSON)        ← save/load/export/import
        ↕ serialize/deserialize
BuilderState (runtime)            ← stores, undo/redo, validation
        ↕ flow-adapter
Svelte Flow nodes/edges (render)  ← canvas, drag-drop, visual
```

### WorkflowDefinition format

```json
{
  "id": "wf_abc123",
  "name": "Order Processing",
  "version": 1,
  "queueName": "default",
  "priority": 0,
  "timeout": 3600,
  "retryPolicy": {
    "maxAttempts": 3,
    "initialInterval": "1s",
    "backoffCoefficient": 2
  },
  "steps": [
    {
      "id": "node_a1b2c3",
      "type": "activity",
      "label": "Process Payment",
      "config": {
        "functionName": "processPayment",
        "taskQueue": "default"
      },
      "next": "node_d4e5f6"
    },
    {
      "id": "node_d4e5f6",
      "type": "condition",
      "label": "Payment OK?",
      "config": {
        "expression": "result.success === true"
      },
      "next": [
        { "condition": "true", "target": "node_g7h8" },
        { "condition": "false", "target": "node_i9j0" }
      ]
    }
  ]
}
```

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Cmd/Ctrl + Z` | Undo |
| `Cmd/Ctrl + Shift + Z` | Redo |
| `Delete` / `Backspace` | Delete selected node or edge |
| `Cmd/Ctrl + D` | Duplicate selected node |
| `Escape` | Clear selection |

## Validation

The builder validates workflows in real-time:

| Rule | Severity | Description |
|------|----------|-------------|
| Workflow name required | Error | Workflow must have a name |
| Orphan nodes | Warning | Nodes with no connections (when >1 node exists) |
| No start node | Error | All nodes have incoming edges (cycle with no entry) |
| Cycle detection | Warning | Graph contains cycles (ok for loops, flag for review) |
| Required fields | Error | Per-type: activity needs `functionName`, httpCall needs `url`, etc. |
| Invalid edge references | Error | Edge source/target references non-existent node |

## AI Assistant

The builder includes an optional AI chatbot (sidebar "AI" tab) that builds, edits, and fixes workflows through natural language.

### How it works

1. User types a request (e.g., "Create an order processing workflow")
2. The agent sends the current workflow state + message to the LLM
3. The LLM responds with tool calls (`add_node`, `connect_nodes`, etc.)
4. Each tool call maps to a `builderStore` method — changes appear on canvas in real-time
5. All AI changes go through the store, so undo/redo works

### Available tools

| Tool | Description |
|------|-------------|
| `add_node` | Create a step with type, label, and config |
| `connect_nodes` | Wire two nodes together |
| `edit_node` | Change label, description, or config |
| `delete_node` | Remove a node and its connections |
| `edit_workflow` | Set workflow name, queue, priority |
| `validate_workflow` | Run validation, return issues |
| `get_workflow_state` | Read current workflow as JSON |

### Provider configuration

Default: Movan Azure OpenAI Proxy (`api.openai.com/v1`, model `gpt-4o`).

The AI module supports two providers:
- **OpenAI-compatible** (default) — any endpoint that implements `/v1/chat/completions` with streaming and tool_calls
- **Anthropic** — Claude API with Messages streaming

To change provider, edit `DEFAULT_AGENT_CONFIG` in `ai/types.ts`:

```typescript
export const DEFAULT_AGENT_CONFIG = {
  baseUrl: 'https://your-api.com/v1',
  model: 'gpt-4o',
  maxTokens: 4096,
  provider: 'openai'  // or 'anthropic'
};
```

### API key

Stored in `localStorage` under `duradx-builder-ai-key`. A default key is pre-configured. Users can change it in the AI tab settings.

## Reusing in Another App

The builder has **zero imports from DuraDX** (`$api`, `$services`, `$stores`). To use it in a different SvelteKit app:

### 1. Copy the module

```bash
cp -r duradx-console/src/lib/builder/ your-app/src/lib/builder/
cd your-app && pnpm add @xyflow/svelte
```

### 2. Provide CSS variables

The builder uses CSS custom properties for theming. Add these to your app's global CSS:

```css
:root {
  --color-bg-primary: #ffffff;
  --color-bg-secondary: #f9fafb;
  --color-bg-tertiary: #f3f4f6;
  --color-text-primary: #111827;
  --color-text-secondary: #6b7280;
  --color-text-muted: #9ca3af;
  --color-border: #e5e7eb;
  --color-border-hover: #d1d5db;
  --duradx-primary: #7c3aed;
  --duradx-primary-dark: #5b21b6;
  --duradx-font-code: 'JetBrains Mono', monospace;
}

/* Dark mode */
.dark {
  --color-bg-primary: #0f172a;
  --color-bg-secondary: #1e293b;
  --color-bg-tertiary: #334155;
  --color-text-primary: #f1f5f9;
  --color-text-secondary: #cbd5e1;
  --color-text-muted: #94a3b8;
  --color-border: #334155;
  --color-border-hover: #475569;
  --duradx-primary: #a78bfa;
}
```

### 3. Import and use

```svelte
<script>
  import BuilderCanvas from '$lib/builder/canvas/BuilderCanvas.svelte';
  import BuilderToolbar from '$lib/builder/toolbar/BuilderToolbar.svelte';
  import NodePalette from '$lib/builder/panels/NodePalette.svelte';
  import PropertyPanel from '$lib/builder/panels/PropertyPanel.svelte';
  import { builderStore, serializeToJson, deserializeFromJson } from '$lib/builder';

  // Save workflow
  function save() {
    const json = serializeToJson(builderStore.state);
    fetch('/api/workflows', { method: 'POST', body: json });
  }

  // Load workflow
  async function load(id) {
    const res = await fetch(`/api/workflows/${id}`);
    builderStore.loadState(deserializeFromJson(await res.text()));
  }
</script>
```

### 4. Customize step types (optional)

Edit `constants.ts` → `STEP_TYPE_REGISTRY` to add, remove, or modify step types.

## Requirements

- Svelte 5 (runes)
- SvelteKit 2
- Tailwind CSS 4
- `@xyflow/svelte` ^1.5.0

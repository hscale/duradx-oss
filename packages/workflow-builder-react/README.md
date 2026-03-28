# @duradx/workflow-builder-react

Visual drag-and-drop workflow builder for React. Powered by [React Flow](https://reactflow.dev) + [Zustand](https://zustand.docs.pmnd.rs).

## Install

```bash
npm install @duradx/workflow-builder-react @xyflow/react zustand
```

## Quick Start

```tsx
import {
  BuilderCanvas, BuilderToolbar, NodePalette, PropertyPanel,
  useBuilderStore, serializeToJson
} from '@duradx/workflow-builder-react';
import '@duradx/workflow-builder-react/styles.css';

function WorkflowBuilder() {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100vh' }}>
      <BuilderToolbar onSave={(json) => console.log(json)} />
      <div style={{ display: 'flex', flex: 1 }}>
        <aside style={{ width: 320 }}><NodePalette /></aside>
        <main style={{ flex: 1 }}><BuilderCanvas /></main>
        <aside style={{ width: 320 }}><PropertyPanel /></aside>
      </div>
    </div>
  );
}
```

## Features

- 13 step types (Activity, HTTP, Condition, Parallel, Loop, Wait, Signal, Timer, Child Workflow, Compensation, Transform, Validate, Notify)
- Custom flow control nodes (diamond Condition, fork/join Parallel, dashed Loop)
- Property editors for each step type
- Drag-and-drop from palette to canvas
- Undo/redo (50-step history)
- Validation engine
- JSON import/export
- AI chatbot assistant (optional)
- Dark mode support

## Stores (Zustand)

```tsx
import { useBuilderStore, useValidationStore, useChatStore } from '@duradx/workflow-builder-react';

// Read state
const nodes = useBuilderStore((s) => s.nodes);
const isValid = useValidationStore((s) => s.isValid);

// Mutate
useBuilderStore.getState().addNode('activity');
useBuilderStore.getState().addEdge(sourceId, targetId);
```

## Serialization

```tsx
import { serializeToJson, deserializeFromJson } from '@duradx/workflow-builder-react';

// Save
const json = serializeToJson(useBuilderStore.getState());

// Load
useBuilderStore.getState().loadState(deserializeFromJson(json));
```

## Requirements

- React 18 or 19
- @xyflow/react ^12.0.0
- zustand ^5.0.0

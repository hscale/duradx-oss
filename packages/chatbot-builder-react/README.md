# @duradx/chatbot-builder-react

Visual drag-and-drop chatbot flow builder for React. Design conversational AI flows with a canvas-based UI, live chat preview, and AI assistant.

## Install

```bash
npm install @duradx/chatbot-builder-react @xyflow/react zustand
```

## Quick Start

```tsx
import {
  BuilderCanvas, BuilderToolbar, NodePalette, PropertyPanel, ChatPreview,
  useChatBuilderStore
} from '@duradx/chatbot-builder-react';
import '@duradx/chatbot-builder-react/styles.css';

function ChatbotBuilder() {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100vh' }}>
      <BuilderToolbar />
      <div style={{ display: 'flex', flex: 1 }}>
        <aside style={{ width: 280 }}><NodePalette /></aside>
        <main style={{ flex: 1 }}><BuilderCanvas /></main>
        <aside style={{ width: 360 }}><ChatPreview /></aside>
        <aside style={{ width: 300 }}><PropertyPanel /></aside>
      </div>
    </div>
  );
}
```

## Features

- **15 node types**: Messages, buttons, quick replies, carousels, questions, intents, conditions, variables, AI reply, API calls, handoff, delay, end chat, go-to-flow
- **Custom nodes**: Chat bubble preview, button pills with per-button handles, diamond intent/condition, sparkle AI node, terminal end node
- **Live chat preview**: Walk the conversation graph interactively — click buttons, pick intents, see typing indicators
- **AI assistant**: Natural language flow building via tool-use ("Create a support chatbot with FAQ and human handoff")
- **16 type-specific editors**: Rich configuration for each node type
- **Validation**: Required fields, orphan detection, missing connections
- **Undo/redo**: 50-step history
- **Import/Export**: JSON serialization

## Node Types

| Category | Types |
|----------|-------|
| **Message** | sendMessage, sendImage, sendCarousel |
| **Input** | askQuestion, askButtons, askQuickReply |
| **Logic** | intentMatch, condition, setVariable |
| **Integration** | aiReply, apiCall |
| **Action** | handoff, endChat, goToFlow, delay |

## Requirements

- React 18 or 19
- @xyflow/react ^12.0.0
- zustand ^5.0.0

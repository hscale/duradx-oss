/**
 * Workflow Builder — Main Store (Svelte 5 runes)
 */

import type {
	BuilderState,
	BuilderNode,
	BuilderEdge,
	BuilderMode,
	WorkflowMeta,
	StepType,
	StepConfig
} from '../types';
import { createDefaultBuilderState, createDefaultWorkflowMeta } from '../types';

function deepClone<T>(obj: T): T {
	return JSON.parse(JSON.stringify(obj));
}
import { STEP_TYPE_REGISTRY, NODE_SPACING_X, NODE_SPACING_Y } from '../constants';
import { historyStore } from './history-store.svelte';

function createBuilderStore() {
	let state = $state<BuilderState>(createDefaultBuilderState());

	function reset(): void {
		state = createDefaultBuilderState();
		historyStore.clear();
	}

	function loadState(newState: BuilderState): void {
		state = { ...newState, isDirty: false };
		historyStore.clear();
		historyStore.push('Load workflow', state.nodes, state.edges);
	}

	// ─── Node Operations ───────────────────────────────

	function addNode(type: StepType, position?: { x: number; y: number }): BuilderNode {
		const info = STEP_TYPE_REGISTRY[type];
		const id = `node_${crypto.randomUUID().slice(0, 8)}`;

		const pos = position ?? computeNextPosition();

		const node: BuilderNode = {
			id,
			type,
			label: info.label,
			config: info.defaultConfig() as StepConfig,
			position: pos
		};

		state.nodes = [...state.nodes, node];
		state.isDirty = true;
		state.selectedNodeId = id;
		state.selectedEdgeId = null;
		historyStore.push(`Add ${info.label}`, state.nodes, state.edges);
		return node;
	}

	function updateNode(id: string, updates: Partial<Omit<BuilderNode, 'id'>>): void {
		state.nodes = state.nodes.map((n) => (n.id === id ? { ...n, ...updates } : n));
		state.isDirty = true;
	}

	function updateNodePosition(id: string, position: { x: number; y: number }): void {
		state.nodes = state.nodes.map((n) => (n.id === id ? { ...n, position } : n));
	}

	function deleteNode(id: string): void {
		const node = state.nodes.find((n) => n.id === id);
		if (!node) return;

		state.nodes = state.nodes.filter((n) => n.id !== id);
		state.edges = state.edges.filter((e) => e.source !== id && e.target !== id);
		state.isDirty = true;

		if (state.selectedNodeId === id) state.selectedNodeId = null;
		historyStore.push(`Delete ${node.label}`, state.nodes, state.edges);
	}

	function duplicateNode(id: string): BuilderNode | null {
		const source = state.nodes.find((n) => n.id === id);
		if (!source) return null;

		const newId = `node_${crypto.randomUUID().slice(0, 8)}`;
		const node: BuilderNode = {
			...deepClone(source),
			id: newId,
			label: `${source.label} (copy)`,
			position: { x: source.position.x + 40, y: source.position.y + 40 }
		};

		state.nodes = [...state.nodes, node];
		state.isDirty = true;
		state.selectedNodeId = newId;
		historyStore.push(`Duplicate ${source.label}`, state.nodes, state.edges);
		return node;
	}

	// ─── Edge Operations ───────────────────────────────

	function addEdge(
		source: string,
		target: string,
		type: BuilderEdge['type'] = 'default',
		label?: string,
		sourceHandle?: string,
		targetHandle?: string
	): BuilderEdge | null {
		// Prevent duplicate edges (same source+target+handles)
		if (state.edges.some((e) => e.source === source && e.target === target && e.sourceHandle === sourceHandle && e.targetHandle === targetHandle)) {
			return null;
		}
		// Prevent self-loops
		if (source === target) return null;

		const edge: BuilderEdge = {
			id: `edge_${crypto.randomUUID().slice(0, 8)}`,
			source,
			target,
			sourceHandle,
			targetHandle,
			type,
			label
		};

		state.edges = [...state.edges, edge];
		state.isDirty = true;
		historyStore.push('Add connection', state.nodes, state.edges);
		return edge;
	}

	function updateEdge(id: string, updates: Partial<Omit<BuilderEdge, 'id'>>): void {
		state.edges = state.edges.map((e) => (e.id === id ? { ...e, ...updates } : e));
		state.isDirty = true;
	}

	function deleteEdge(id: string): void {
		state.edges = state.edges.filter((e) => e.id !== id);
		state.isDirty = true;
		if (state.selectedEdgeId === id) state.selectedEdgeId = null;
		historyStore.push('Delete connection', state.nodes, state.edges);
	}

	// ─── Selection ─────────────────────────────────────

	function selectNode(id: string | null): void {
		state.selectedNodeId = id;
		state.selectedEdgeId = null;
	}

	function selectEdge(id: string | null): void {
		state.selectedEdgeId = id;
		state.selectedNodeId = null;
	}

	function clearSelection(): void {
		state.selectedNodeId = null;
		state.selectedEdgeId = null;
	}

	// ─── Workflow Meta ─────────────────────────────────

	function updateWorkflowMeta(updates: Partial<WorkflowMeta>): void {
		state.workflow = { ...state.workflow, ...updates };
		state.isDirty = true;
	}

	// ─── Mode & View ───────────────────────────────────

	function setMode(mode: BuilderMode): void {
		state.mode = mode;
	}

	function setZoom(zoom: number): void {
		state.zoom = Math.max(0.25, Math.min(2, zoom));
	}

	function setPan(pan: { x: number; y: number }): void {
		state.pan = pan;
	}

	// ─── Undo/Redo ─────────────────────────────────────

	function undo(): void {
		const entry = historyStore.undo();
		if (entry) {
			state.nodes = deepClone(entry.nodes);
			state.edges = deepClone(entry.edges);
			state.isDirty = true;
		}
	}

	function redo(): void {
		const entry = historyStore.redo();
		if (entry) {
			state.nodes = deepClone(entry.nodes);
			state.edges = deepClone(entry.edges);
			state.isDirty = true;
		}
	}

	// ─── Helpers ───────────────────────────────────────

	function computeNextPosition(): { x: number; y: number } {
		if (state.nodes.length === 0) {
			return { x: 100, y: 100 };
		}
		const maxY = Math.max(...state.nodes.map((n) => n.position.y));
		return { x: 100, y: maxY + NODE_SPACING_Y };
	}

	function getNode(id: string): BuilderNode | undefined {
		return state.nodes.find((n) => n.id === id);
	}

	function getEdge(id: string): BuilderEdge | undefined {
		return state.edges.find((e) => e.id === id);
	}

	return {
		get state() {
			return state;
		},
		get nodes() {
			return state.nodes;
		},
		get edges() {
			return state.edges;
		},
		get selectedNode() {
			return state.selectedNodeId ? state.nodes.find((n) => n.id === state.selectedNodeId) : null;
		},
		get selectedEdge() {
			return state.selectedEdgeId ? state.edges.find((e) => e.id === state.selectedEdgeId) : null;
		},
		get workflow() {
			return state.workflow;
		},
		get isDirty() {
			return state.isDirty;
		},
		get mode() {
			return state.mode;
		},
		get zoom() {
			return state.zoom;
		},
		get pan() {
			return state.pan;
		},
		reset,
		loadState,
		addNode,
		updateNode,
		updateNodePosition,
		deleteNode,
		duplicateNode,
		addEdge,
		updateEdge,
		deleteEdge,
		selectNode,
		selectEdge,
		clearSelection,
		updateWorkflowMeta,
		setMode,
		setZoom,
		setPan,
		undo,
		redo,
		getNode,
		getEdge
	};
}

export const builderStore = createBuilderStore();

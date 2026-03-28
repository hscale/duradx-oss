import { create } from 'zustand';
import type {
	BuilderState, BuilderNode, BuilderEdge, BuilderMode, WorkflowMeta, NodeType, NodeConfig
} from '../types';
import { createDefaultBuilderState } from '../types';
import { NODE_TYPE_REGISTRY, NODE_SPACING_Y } from '../constants';
import { useHistoryStore } from './history-store';

function deepClone<T>(obj: T): T {
	return JSON.parse(JSON.stringify(obj));
}

interface BuilderActions {
	reset: () => void;
	loadState: (state: BuilderState) => void;
	addNode: (type: NodeType, position?: { x: number; y: number }) => BuilderNode;
	updateNode: (id: string, updates: Partial<Omit<BuilderNode, 'id'>>) => void;
	updateNodePosition: (id: string, position: { x: number; y: number }) => void;
	deleteNode: (id: string) => void;
	duplicateNode: (id: string) => BuilderNode | null;
	addEdge: (source: string, target: string, type?: BuilderEdge['type'], label?: string, sourceHandle?: string, targetHandle?: string) => BuilderEdge | null;
	updateEdge: (id: string, updates: Partial<Omit<BuilderEdge, 'id'>>) => void;
	deleteEdge: (id: string) => void;
	selectNode: (id: string | null) => void;
	selectEdge: (id: string | null) => void;
	clearSelection: () => void;
	updateWorkflowMeta: (updates: Partial<WorkflowMeta>) => void;
	setMode: (mode: BuilderMode) => void;
	setZoom: (zoom: number) => void;
	setPan: (pan: { x: number; y: number }) => void;
	undo: () => void;
	redo: () => void;
	getNode: (id: string) => BuilderNode | undefined;
	getEdge: (id: string) => BuilderEdge | undefined;
}

type BuilderStore = BuilderState & BuilderActions;

export const useBuilderStore = create<BuilderStore>((set, get) => ({
	...createDefaultBuilderState(),

	reset: () => {
		set(createDefaultBuilderState());
		useHistoryStore.getState().clear();
	},

	loadState: (newState) => {
		set({ ...newState, isDirty: false });
		useHistoryStore.getState().clear();
		useHistoryStore.getState().push('Load workflow', newState.nodes, newState.edges);
	},

	addNode: (type, position) => {
		const info = NODE_TYPE_REGISTRY[type];
		const id = `node_${crypto.randomUUID().slice(0, 8)}`;
		const state = get();
		const pos = position ?? {
			x: 100,
			y: state.nodes.length === 0 ? 100 : Math.max(...state.nodes.map((n) => n.position.y)) + NODE_SPACING_Y
		};
		const node: BuilderNode = {
			id, type,
			label: info?.label || type,
			config: (info?.defaultConfig?.() || {}) as NodeConfig,
			position: pos
		};
		const nodes = [...state.nodes, node];
		set({ nodes, isDirty: true, selectedNodeId: id, selectedEdgeId: null });
		useHistoryStore.getState().push(`Add ${info?.label || type}`, nodes, state.edges);
		return node;
	},

	updateNode: (id, updates) => {
		set((s) => ({ nodes: s.nodes.map((n) => (n.id === id ? { ...n, ...updates } : n)), isDirty: true }));
	},

	updateNodePosition: (id, position) => {
		set((s) => ({ nodes: s.nodes.map((n) => (n.id === id ? { ...n, position } : n)) }));
	},

	deleteNode: (id) => {
		const state = get();
		const node = state.nodes.find((n) => n.id === id);
		if (!node) return;
		const nodes = state.nodes.filter((n) => n.id !== id);
		const edges = state.edges.filter((e) => e.source !== id && e.target !== id);
		set({
			nodes, edges, isDirty: true,
			selectedNodeId: state.selectedNodeId === id ? null : state.selectedNodeId
		});
		useHistoryStore.getState().push(`Delete ${node.label}`, nodes, edges);
	},

	duplicateNode: (id) => {
		const state = get();
		const source = state.nodes.find((n) => n.id === id);
		if (!source) return null;
		const newId = `node_${crypto.randomUUID().slice(0, 8)}`;
		const node: BuilderNode = {
			...deepClone(source), id: newId, label: `${source.label} (copy)`,
			position: { x: source.position.x + 40, y: source.position.y + 40 }
		};
		const nodes = [...state.nodes, node];
		set({ nodes, isDirty: true, selectedNodeId: newId });
		useHistoryStore.getState().push(`Duplicate ${source.label}`, nodes, state.edges);
		return node;
	},

	addEdge: (source, target, type = 'default', label, sourceHandle, targetHandle) => {
		const state = get();
		if (state.edges.some((e) => e.source === source && e.target === target && e.sourceHandle === sourceHandle && e.targetHandle === targetHandle)) return null;
		if (source === target) return null;
		const edge: BuilderEdge = {
			id: `edge_${crypto.randomUUID().slice(0, 8)}`, source, target, sourceHandle, targetHandle, type, label
		};
		const edges = [...state.edges, edge];
		set({ edges, isDirty: true });
		useHistoryStore.getState().push('Add connection', state.nodes, edges);
		return edge;
	},

	updateEdge: (id, updates) => {
		set((s) => ({ edges: s.edges.map((e) => (e.id === id ? { ...e, ...updates } : e)), isDirty: true }));
	},

	deleteEdge: (id) => {
		const state = get();
		const edges = state.edges.filter((e) => e.id !== id);
		set({
			edges, isDirty: true,
			selectedEdgeId: state.selectedEdgeId === id ? null : state.selectedEdgeId
		});
		useHistoryStore.getState().push('Delete connection', state.nodes, edges);
	},

	selectNode: (id) => set({ selectedNodeId: id, selectedEdgeId: null }),
	selectEdge: (id) => set({ selectedEdgeId: id, selectedNodeId: null }),
	clearSelection: () => set({ selectedNodeId: null, selectedEdgeId: null }),

	updateWorkflowMeta: (updates) => {
		set((s) => ({ workflow: { ...s.workflow, ...updates }, isDirty: true }));
	},

	setMode: (mode) => set({ mode }),
	setZoom: (zoom) => set({ zoom: Math.max(0.25, Math.min(2, zoom)) }),
	setPan: (pan) => set({ pan }),

	undo: () => {
		const entry = useHistoryStore.getState().undo();
		if (entry) set({ nodes: deepClone(entry.nodes), edges: deepClone(entry.edges), isDirty: true });
	},

	redo: () => {
		const entry = useHistoryStore.getState().redo();
		if (entry) set({ nodes: deepClone(entry.nodes), edges: deepClone(entry.edges), isDirty: true });
	},

	getNode: (id) => get().nodes.find((n) => n.id === id),
	getEdge: (id) => get().edges.find((e) => e.id === id)
}));

import { create } from 'zustand';
import type { ChatBuilderState, ChatNode, ChatEdge, ChatFlowMeta, ChatNodeType, ChatNodeConfig } from '../types';
import { createDefaultState } from '../types';
import { NODE_REGISTRY, NODE_SPACING_Y } from '../constants';
import { useHistoryStore } from './history-store';

function deepClone<T>(obj: T): T { return JSON.parse(JSON.stringify(obj)); }

interface BuilderActions {
	reset: () => void;
	loadState: (state: ChatBuilderState) => void;
	addNode: (type: ChatNodeType, position?: { x: number; y: number }) => ChatNode;
	updateNode: (id: string, updates: Partial<Omit<ChatNode, 'id'>>) => void;
	updateNodePosition: (id: string, position: { x: number; y: number }) => void;
	deleteNode: (id: string) => void;
	duplicateNode: (id: string) => ChatNode | null;
	addEdge: (source: string, target: string, type?: ChatEdge['type'], label?: string, sourceHandle?: string, targetHandle?: string) => ChatEdge | null;
	deleteEdge: (id: string) => void;
	selectNode: (id: string | null) => void;
	selectEdge: (id: string | null) => void;
	clearSelection: () => void;
	updateFlowMeta: (updates: Partial<ChatFlowMeta>) => void;
	setMode: (mode: 'select' | 'connect' | 'pan') => void;
	undo: () => void;
	redo: () => void;
	getNode: (id: string) => ChatNode | undefined;
	getEdge: (id: string) => ChatEdge | undefined;
}

export const useChatBuilderStore = create<ChatBuilderState & BuilderActions>((set, get) => ({
	...createDefaultState(),

	reset: () => { set(createDefaultState()); useHistoryStore.getState().clear(); },
	loadState: (s) => { set({ ...s, isDirty: false }); useHistoryStore.getState().clear(); useHistoryStore.getState().push('Load', s.nodes, s.edges); },

	addNode: (type, position) => {
		const info = NODE_REGISTRY[type];
		const id = `chat_${crypto.randomUUID().slice(0, 8)}`;
		const s = get();
		const pos = position ?? { x: 100, y: s.nodes.length === 0 ? 100 : Math.max(...s.nodes.map((n) => n.position.y)) + NODE_SPACING_Y };
		const node: ChatNode = { id, type, label: info.label, config: info.defaultConfig() as ChatNodeConfig, position: pos };
		const nodes = [...s.nodes, node];
		set({ nodes, isDirty: true, selectedNodeId: id, selectedEdgeId: null });
		useHistoryStore.getState().push(`Add ${info.label}`, nodes, s.edges);
		return node;
	},

	updateNode: (id, updates) => set((s) => ({ nodes: s.nodes.map((n) => n.id === id ? { ...n, ...updates } : n), isDirty: true })),
	updateNodePosition: (id, position) => set((s) => ({ nodes: s.nodes.map((n) => n.id === id ? { ...n, position } : n) })),

	deleteNode: (id) => {
		const s = get(); const node = s.nodes.find((n) => n.id === id); if (!node) return;
		const nodes = s.nodes.filter((n) => n.id !== id);
		const edges = s.edges.filter((e) => e.source !== id && e.target !== id);
		set({ nodes, edges, isDirty: true, selectedNodeId: s.selectedNodeId === id ? null : s.selectedNodeId });
		useHistoryStore.getState().push(`Delete ${node.label}`, nodes, edges);
	},

	duplicateNode: (id) => {
		const s = get(); const src = s.nodes.find((n) => n.id === id); if (!src) return null;
		const newId = `chat_${crypto.randomUUID().slice(0, 8)}`;
		const node: ChatNode = { ...deepClone(src), id: newId, label: `${src.label} (copy)`, position: { x: src.position.x + 40, y: src.position.y + 40 } };
		const nodes = [...s.nodes, node];
		set({ nodes, isDirty: true, selectedNodeId: newId });
		useHistoryStore.getState().push(`Duplicate ${src.label}`, nodes, s.edges);
		return node;
	},

	addEdge: (source, target, type = 'default', label, sourceHandle, targetHandle) => {
		const s = get();
		if (s.edges.some((e) => e.source === source && e.target === target && e.sourceHandle === sourceHandle)) return null;
		if (source === target) return null;
		const edge: ChatEdge = { id: `cedge_${crypto.randomUUID().slice(0, 8)}`, source, target, sourceHandle, targetHandle, type, label };
		const edges = [...s.edges, edge];
		set({ edges, isDirty: true });
		useHistoryStore.getState().push('Connect', s.nodes, edges);
		return edge;
	},

	deleteEdge: (id) => {
		const s = get(); const edges = s.edges.filter((e) => e.id !== id);
		set({ edges, isDirty: true, selectedEdgeId: s.selectedEdgeId === id ? null : s.selectedEdgeId });
		useHistoryStore.getState().push('Disconnect', s.nodes, edges);
	},

	selectNode: (id) => set({ selectedNodeId: id, selectedEdgeId: null }),
	selectEdge: (id) => set({ selectedEdgeId: id, selectedNodeId: null }),
	clearSelection: () => set({ selectedNodeId: null, selectedEdgeId: null }),
	updateFlowMeta: (updates) => set((s) => ({ flow: { ...s.flow, ...updates }, isDirty: true })),
	setMode: (mode) => set({ mode }),

	undo: () => { const e = useHistoryStore.getState().undo(); if (e) set({ nodes: deepClone(e.nodes), edges: deepClone(e.edges), isDirty: true }); },
	redo: () => { const e = useHistoryStore.getState().redo(); if (e) set({ nodes: deepClone(e.nodes), edges: deepClone(e.edges), isDirty: true }); },
	getNode: (id) => get().nodes.find((n) => n.id === id),
	getEdge: (id) => get().edges.find((e) => e.id === id)
}));

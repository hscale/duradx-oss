import { create } from 'zustand';
import type { BuilderNode, BuilderEdge, HistoryEntry } from '../types';

function deepClone<T>(obj: T): T {
	return JSON.parse(JSON.stringify(obj));
}

const MAX_HISTORY = 50;

interface HistoryState {
	undoStack: HistoryEntry[];
	redoStack: HistoryEntry[];
	canUndo: boolean;
	canRedo: boolean;
	undoLabel: string;
	redoLabel: string;
	push: (label: string, nodes: BuilderNode[], edges: BuilderEdge[]) => void;
	undo: () => HistoryEntry | null;
	redo: () => HistoryEntry | null;
	clear: () => void;
}

export const useHistoryStore = create<HistoryState>((set, get) => ({
	undoStack: [],
	redoStack: [],
	canUndo: false,
	canRedo: false,
	undoLabel: '',
	redoLabel: '',

	push: (label, nodes, edges) => {
		set((s) => {
			const newStack = [
				...s.undoStack.slice(-(MAX_HISTORY - 1)),
				{ timestamp: Date.now(), label, nodes: deepClone(nodes), edges: deepClone(edges) }
			];
			return {
				undoStack: newStack,
				redoStack: [],
				canUndo: newStack.length > 1,
				canRedo: false,
				undoLabel: label,
				redoLabel: ''
			};
		});
	},

	undo: () => {
		const { undoStack, redoStack } = get();
		if (undoStack.length <= 1) return null;
		const current = undoStack[undoStack.length - 1];
		const previous = undoStack[undoStack.length - 2];
		const newUndo = undoStack.slice(0, -1);
		const newRedo = [...redoStack, current];
		set({
			undoStack: newUndo,
			redoStack: newRedo,
			canUndo: newUndo.length > 1,
			canRedo: true,
			undoLabel: newUndo.length > 1 ? newUndo[newUndo.length - 1].label : '',
			redoLabel: current.label
		});
		return previous;
	},

	redo: () => {
		const { undoStack, redoStack } = get();
		if (redoStack.length === 0) return null;
		const entry = redoStack[redoStack.length - 1];
		const newRedo = redoStack.slice(0, -1);
		const newUndo = [...undoStack, entry];
		set({
			undoStack: newUndo,
			redoStack: newRedo,
			canUndo: true,
			canRedo: newRedo.length > 0,
			undoLabel: entry.label,
			redoLabel: newRedo.length > 0 ? newRedo[newRedo.length - 1].label : ''
		});
		return entry;
	},

	clear: () => set({ undoStack: [], redoStack: [], canUndo: false, canRedo: false, undoLabel: '', redoLabel: '' })
}));

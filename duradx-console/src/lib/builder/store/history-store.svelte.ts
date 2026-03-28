/**
 * Workflow Builder — History Store (Undo/Redo)
 */

import type { BuilderNode, BuilderEdge, HistoryEntry } from '../types';

function deepClone<T>(obj: T): T {
	return JSON.parse(JSON.stringify(obj));
}

const MAX_HISTORY = 50;

function createHistoryStore() {
	let undoStack = $state<HistoryEntry[]>([]);
	let redoStack = $state<HistoryEntry[]>([]);

	function push(label: string, nodes: BuilderNode[], edges: BuilderEdge[]): void {
		undoStack = [
			...undoStack.slice(-(MAX_HISTORY - 1)),
			{
				timestamp: Date.now(),
				label,
				nodes: deepClone(nodes),
				edges: deepClone(edges)
			}
		];
		redoStack = [];
	}

	function undo(): HistoryEntry | null {
		if (undoStack.length <= 1) return null;

		const current = undoStack[undoStack.length - 1];
		const previous = undoStack[undoStack.length - 2];

		undoStack = undoStack.slice(0, -1);
		redoStack = [...redoStack, current];

		return previous;
	}

	function redo(): HistoryEntry | null {
		if (redoStack.length === 0) return null;

		const entry = redoStack[redoStack.length - 1];
		redoStack = redoStack.slice(0, -1);
		undoStack = [...undoStack, entry];

		return entry;
	}

	function clear(): void {
		undoStack = [];
		redoStack = [];
	}

	return {
		get canUndo() {
			return undoStack.length > 1;
		},
		get canRedo() {
			return redoStack.length > 0;
		},
		get undoLabel() {
			return undoStack.length > 1 ? undoStack[undoStack.length - 1].label : '';
		},
		get redoLabel() {
			return redoStack.length > 0 ? redoStack[redoStack.length - 1].label : '';
		},
		push,
		undo,
		redo,
		clear
	};
}

export const historyStore = createHistoryStore();

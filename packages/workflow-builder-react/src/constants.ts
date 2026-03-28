/**
 * Workflow Builder — Constants & Step Type Registry
 */

import type { NodeType, NodeConfig } from './types';

// ─── Node Type Registry ──────────────────────────────────

export interface NodeTypeInfo {
	type: NodeType;
	label: string;
	description: string;
	icon: string; // SVG path
	category: NodeCategory;
	color: string; // Tailwind color class
	colorHex: string; // Hex for canvas rendering
	defaultConfig: () => NodeConfig;
}

/** Node category — extensible string. */
export type NodeCategory = string;

export const NODE_CATEGORIES: Record<string, { label: string; description: string }> = {
	core: { label: 'Core', description: 'Basic execution nodes' },
	flow: { label: 'Flow Control', description: 'Branching, loops, and parallelism' },
	integration: { label: 'Integration', description: 'External calls and messaging' },
	utility: { label: 'Utility', description: 'Data transformation and validation' }
};

/**
 * Mutable node type registry. Consumers can add custom types via registerNodeTypes().
 * Built-in DuraDX types are pre-registered below.
 */
export const NODE_TYPE_REGISTRY: Record<string, NodeTypeInfo> = {
	activity: {
		type: 'activity',
		label: 'Activity',
		description: 'Execute a function or task',
		icon: 'M13 10V3L4 14h7v7l9-11h-7z',
		category: 'core',
		color: 'violet',
		colorHex: '#8b5cf6',
		defaultConfig: () => ({
			functionName: '',
			taskQueue: 'default',
			retryPolicy: { maxAttempts: 3, initialInterval: '1s', backoffCoefficient: 2 }
		})
	},
	httpCall: {
		type: 'httpCall',
		label: 'HTTP Call',
		description: 'Make an HTTP request',
		icon: 'M21 12a9 9 0 01-9 9m9-9a9 9 0 00-9-9m9 9H3m9 9a9 9 0 01-9-9m9 9c1.657 0 3-4.03 3-9s-1.343-9-3-9m0 18c-1.657 0-3-4.03-3-9s1.343-9 3-9m-9 9a9 9 0 019-9',
		category: 'integration',
		color: 'cyan',
		colorHex: '#06b6d4',
		defaultConfig: () => ({
			method: 'GET' as const,
			url: '',
			headers: {},
			timeout: 30
		})
	},
	condition: {
		type: 'condition',
		label: 'Condition',
		description: 'Branch based on a condition',
		icon: 'M8 9l4-4 4 4m0 6l-4 4-4-4',
		category: 'flow',
		color: 'amber',
		colorHex: '#f59e0b',
		defaultConfig: () => ({
			expression: '',
			trueBranch: '',
			falseBranch: ''
		})
	},
	parallel: {
		type: 'parallel',
		label: 'Parallel',
		description: 'Execute branches in parallel',
		icon: 'M9 17V7m0 10a2 2 0 01-2 2H5a2 2 0 01-2-2V7a2 2 0 012-2h2a2 2 0 012 2m0 10a2 2 0 002 2h2a2 2 0 002-2M9 7a2 2 0 012-2h2a2 2 0 012 2m0 10V7',
		category: 'flow',
		color: 'purple',
		colorHex: '#a855f7',
		defaultConfig: () => ({
			branches: [],
			waitAll: true
		})
	},
	loop: {
		type: 'loop',
		label: 'Loop',
		description: 'Repeat steps based on condition',
		icon: 'M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15',
		category: 'flow',
		color: 'orange',
		colorHex: '#f97316',
		defaultConfig: () => ({
			condition: '',
			maxIterations: 100,
			body: []
		})
	},
	wait: {
		type: 'wait',
		label: 'Wait',
		description: 'Pause for a duration',
		icon: 'M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z',
		category: 'utility',
		color: 'slate',
		colorHex: '#64748b',
		defaultConfig: () => ({
			duration: 'PT5S'
		})
	},
	signal: {
		type: 'signal',
		label: 'Signal',
		description: 'Send or receive a signal',
		icon: 'M15 17h5l-1.405-1.405A2.032 2.032 0 0118 14.158V11a6.002 6.002 0 00-4-5.659V5a2 2 0 10-4 0v.341C7.67 6.165 6 8.388 6 11v3.159c0 .538-.214 1.055-.595 1.436L4 17h5m6 0v1a3 3 0 11-6 0v-1m6 0H9',
		category: 'integration',
		color: 'rose',
		colorHex: '#f43f5e',
		defaultConfig: () => ({
			signalName: '',
			direction: 'receive' as const
		})
	},
	timer: {
		type: 'timer',
		label: 'Timer',
		description: 'Schedule or delay execution',
		icon: 'M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z',
		category: 'utility',
		color: 'teal',
		colorHex: '#14b8a6',
		defaultConfig: () => ({
			delay: 'PT1M'
		})
	},
	childWorkflow: {
		type: 'childWorkflow',
		label: 'Child Workflow',
		description: 'Spawn a child workflow',
		icon: 'M4 5a1 1 0 011-1h14a1 1 0 011 1v2a1 1 0 01-1 1H5a1 1 0 01-1-1V5zM4 13a1 1 0 011-1h6a1 1 0 011 1v6a1 1 0 01-1 1H5a1 1 0 01-1-1v-6zM16 13a1 1 0 011-1h2a1 1 0 011 1v6a1 1 0 01-1 1h-2a1 1 0 01-1-1v-6z',
		category: 'core',
		color: 'indigo',
		colorHex: '#6366f1',
		defaultConfig: () => ({
			workflowName: '',
			input: ''
		})
	},
	compensation: {
		type: 'compensation',
		label: 'Compensation',
		description: 'Rollback/undo step',
		icon: 'M3 10h10a8 8 0 018 8v2M3 10l6 6m-6-6l6-6',
		category: 'core',
		color: 'red',
		colorHex: '#ef4444',
		defaultConfig: () => ({
			compensateFor: '',
			functionName: ''
		})
	},
	transform: {
		type: 'transform',
		label: 'Transform',
		description: 'Transform data between steps',
		icon: 'M7 16V4m0 0L3 8m4-4l4 4m6 0v12m0 0l4-4m-4 4l-4-4',
		category: 'utility',
		color: 'emerald',
		colorHex: '#10b981',
		defaultConfig: () => ({
			expression: '',
			outputVariable: ''
		})
	},
	validate: {
		type: 'validate',
		label: 'Validate',
		description: 'Validate data against schema',
		icon: 'M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z',
		category: 'utility',
		color: 'green',
		colorHex: '#22c55e',
		defaultConfig: () => ({
			schema: '{}',
			input: ''
		})
	},
	notify: {
		type: 'notify',
		label: 'Notify',
		description: 'Send a notification',
		icon: 'M3 8l7.89 5.26a2 2 0 002.22 0L21 8M5 19h14a2 2 0 002-2V7a2 2 0 00-2-2H5a2 2 0 00-2 2v10a2 2 0 002 2z',
		category: 'integration',
		color: 'blue',
		colorHex: '#3b82f6',
		defaultConfig: () => ({
			channel: 'webhook' as const,
			target: '',
			message: ''
		})
	}
};

// ─── Extension API ──────────────────────────────────────

/**
 * Register custom node types. Merges into the existing registry.
 * Call this BEFORE rendering any builder components.
 *
 * @example
 * registerNodeTypes({
 *   'ai-text': { type: 'ai-text', label: 'AI Text', description: 'Generate text with LLM', icon: 'M...', category: 'ai', color: 'blue', colorHex: '#3b82f6', defaultConfig: () => ({}) },
 * });
 */
export function registerNodeTypes(types: Record<string, NodeTypeInfo>): void {
	Object.assign(NODE_TYPE_REGISTRY, types);
}

/**
 * Register custom node categories. Merges into existing categories.
 *
 * @example
 * registerNodeCategories({ ai: { label: 'AI Generation', description: 'AI-powered content creation' } });
 */
export function registerNodeCategories(cats: Record<string, { label: string; description: string }>): void {
	Object.assign(NODE_CATEGORIES, cats);
}

// ─── Layout Constants ────────────────────────────────────

export const GRID_SIZE = 20;
export const NODE_WIDTH = 240;
export const NODE_HEIGHT = 80;
export const NODE_SPACING_X = 300;
export const NODE_SPACING_Y = 120;
export const CANVAS_PADDING = 60;

// ─── Animation Constants ─────────────────────────────────

export const SPRING_CONFIG = { stiffness: 0.15, damping: 0.8 };
export const TRANSITION_DURATION = 200;

// ─── Keyboard Shortcuts ──────────────────────────────────

export const SHORTCUTS = {
	undo: { key: 'z', mod: true },
	redo: { key: 'z', mod: true, shift: true },
	delete: { key: 'Delete', mod: false },
	selectAll: { key: 'a', mod: true },
	save: { key: 's', mod: true },
	export: { key: 'e', mod: true, shift: true },
	zoomIn: { key: '=', mod: true },
	zoomOut: { key: '-', mod: true },
	zoomFit: { key: '0', mod: true },
	escape: { key: 'Escape', mod: false }
} as const;

// ─── Helper: get ordered node types by category ──────────

export function getNodeTypesByCategory(): Map<string, NodeTypeInfo[]> {
	const map = new Map<string, NodeTypeInfo[]>();

	// Initialize all known categories in order
	for (const cat of Object.keys(NODE_CATEGORIES)) {
		map.set(cat, []);
	}

	for (const info of Object.values(NODE_TYPE_REGISTRY)) {
		if (!map.has(info.category)) map.set(info.category, []);
		map.get(info.category)!.push(info);
	}

	return map;
}

// ─── Deprecated Aliases ──────────────────────────────────

/** @deprecated Use NodeTypeInfo */
export type StepTypeInfo = NodeTypeInfo;
/** @deprecated Use NodeCategory */
export type StepCategory = NodeCategory;
/** @deprecated Use NODE_CATEGORIES */
export const STEP_CATEGORIES = NODE_CATEGORIES;
/** @deprecated Use NODE_TYPE_REGISTRY */
export const STEP_TYPE_REGISTRY = NODE_TYPE_REGISTRY;
/** @deprecated Use registerNodeTypes */
export const registerStepTypes = registerNodeTypes;
/** @deprecated Use registerNodeCategories */
export const registerCategories = registerNodeCategories;
/** @deprecated Use getNodeTypesByCategory */
export const getStepTypesByCategory = getNodeTypesByCategory;

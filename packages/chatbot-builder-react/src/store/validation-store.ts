import { create } from 'zustand';
import type { ValidationIssue, ChatNode, ChatEdge, ChatFlowMeta } from '../types';
import { validateFlow } from '../validation/rules';

interface ValidationState {
	issues: ValidationIssue[];
	errors: ValidationIssue[];
	warnings: ValidationIssue[];
	isValid: boolean;
	validate: (nodes: ChatNode[], edges: ChatEdge[], flow: ChatFlowMeta) => ValidationIssue[];
	clear: () => void;
	getIssuesForNode: (nodeId: string) => ValidationIssue[];
}

export const useValidationStore = create<ValidationState>((set, get) => ({
	issues: [], errors: [], warnings: [], isValid: true,
	validate: (nodes, edges, flow) => {
		const issues = validateFlow(nodes, edges, flow);
		const errors = issues.filter((i) => i.severity === 'error');
		set({ issues, errors, warnings: issues.filter((i) => i.severity === 'warning'), isValid: errors.length === 0 });
		return issues;
	},
	clear: () => set({ issues: [], errors: [], warnings: [], isValid: true }),
	getIssuesForNode: (nodeId) => get().issues.filter((i) => i.nodeId === nodeId)
}));

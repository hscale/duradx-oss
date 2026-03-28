import { create } from 'zustand';
import type { ValidationIssue, BuilderNode, BuilderEdge, WorkflowMeta } from '../types';
import { validateWorkflow } from '../validation/rules';

interface ValidationState {
	issues: ValidationIssue[];
	isValidating: boolean;
	errors: ValidationIssue[];
	warnings: ValidationIssue[];
	isValid: boolean;
	validate: (nodes: BuilderNode[], edges: BuilderEdge[], workflow: WorkflowMeta) => ValidationIssue[];
	clear: () => void;
	getIssuesForNode: (nodeId: string) => ValidationIssue[];
	getIssuesForEdge: (edgeId: string) => ValidationIssue[];
}

export const useValidationStore = create<ValidationState>((set, get) => ({
	issues: [],
	isValidating: false,
	errors: [],
	warnings: [],
	isValid: true,

	validate: (nodes, edges, workflow) => {
		set({ isValidating: true });
		const issues = validateWorkflow(nodes, edges, workflow);
		const errors = issues.filter((i) => i.severity === 'error');
		const warnings = issues.filter((i) => i.severity === 'warning');
		set({ issues, errors, warnings, isValid: errors.length === 0, isValidating: false });
		return issues;
	},

	clear: () => set({ issues: [], errors: [], warnings: [], isValid: true }),
	getIssuesForNode: (nodeId) => get().issues.filter((i) => i.nodeId === nodeId),
	getIssuesForEdge: (edgeId) => get().issues.filter((i) => i.edgeId === edgeId)
}));

/**
 * Workflow Builder — Validation Store
 */

import type { ValidationIssue, BuilderNode, BuilderEdge, WorkflowMeta } from '../types';
import { validateWorkflow } from '../validation/rules';

function createValidationStore() {
	let issues = $state<ValidationIssue[]>([]);
	let isValidating = $state(false);

	function validate(
		nodes: BuilderNode[],
		edges: BuilderEdge[],
		workflow: WorkflowMeta
	): ValidationIssue[] {
		isValidating = true;
		issues = validateWorkflow(nodes, edges, workflow);
		isValidating = false;
		return issues;
	}

	function clear(): void {
		issues = [];
	}

	function getIssuesForNode(nodeId: string): ValidationIssue[] {
		return issues.filter((i) => i.nodeId === nodeId);
	}

	function getIssuesForEdge(edgeId: string): ValidationIssue[] {
		return issues.filter((i) => i.edgeId === edgeId);
	}

	return {
		get issues() {
			return issues;
		},
		get errors() {
			return issues.filter((i) => i.severity === 'error');
		},
		get warnings() {
			return issues.filter((i) => i.severity === 'warning');
		},
		get isValid() {
			return issues.filter((i) => i.severity === 'error').length === 0;
		},
		get isValidating() {
			return isValidating;
		},
		validate,
		clear,
		getIssuesForNode,
		getIssuesForEdge
	};
}

export const validationStore = createValidationStore();

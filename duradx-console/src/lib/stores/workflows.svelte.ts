/**
 * DuraDX Console - Workflows Store
 *
 * Workflow list state management with filtering and pagination
 */

import type { ListWorkflowsRequest, WorkflowStatus } from '$api/types';
import type { Workflow } from '$types/workflow';
import type { PaginationState } from '$types/common';
import { workflowService } from '$services/workflow';
import { createPaginationState, pageToOffset } from '$types/common';

const DEFAULT_PAGE_SIZE = 50;

export interface WorkflowFilters {
	status: WorkflowStatus | null;
	workflowName: string;
	workflowIdPrefix: string;
	queueName: string;
	hideInternal: boolean;
	startTime: Date | null;
	endTime: Date | null;
}

const INTERNAL_QUEUE_NAME = '_duradx_internal';

const DEFAULT_FILTERS: WorkflowFilters = {
	status: null,
	workflowName: '',
	workflowIdPrefix: '',
	queueName: '',
	hideInternal: true,
	startTime: null,
	endTime: null
};

function createWorkflowsStore() {
	let workflows = $state<Workflow[]>([]);
	let loading = $state(false);
	let error = $state<string | null>(null);
	let filters = $state<WorkflowFilters>({ ...DEFAULT_FILTERS });
	let page = $state(1);
	let pageSize = $state(DEFAULT_PAGE_SIZE);
	let total = $state(0);
	let sortDesc = $state(true);

	function buildRequest(): ListWorkflowsRequest {
		const request: ListWorkflowsRequest = {
			limit: pageSize,
			offset: pageToOffset(page, pageSize),
			sort_desc: sortDesc,
			load_input: false,
			load_output: false
		};

		if (filters.status) {
			request.status = filters.status;
		}

		if (filters.workflowName.trim()) {
			request.workflow_name = filters.workflowName.trim();
		}

		if (filters.workflowIdPrefix.trim()) {
			request.workflow_id_prefix = filters.workflowIdPrefix.trim();
		}

		if (filters.queueName.trim()) {
			request.queue_name = filters.queueName.trim();
		}

		if (filters.hideInternal && !filters.queueName.trim()) {
			request.exclude_queue_names = [INTERNAL_QUEUE_NAME];
		}

		if (filters.startTime) {
			request.start_time = filters.startTime.getTime();
		}

		if (filters.endTime) {
			request.end_time = filters.endTime.getTime();
		}

		return request;
	}

	async function fetch(): Promise<void> {
		loading = true;
		error = null;

		try {
			const request = buildRequest();
			let result = await workflowService.list(request);

			// Client-side fallback: filter out internal queue workflows
			// in case the backend doesn't support exclude_queue_names yet
			if (filters.hideInternal && !filters.queueName.trim()) {
				result = result.filter((w) => w.queueName !== INTERNAL_QUEUE_NAME);
			}

			workflows = result;
			total = result.length;

			// If we got a full page, there might be more
			if (result.length === pageSize) {
				total = page * pageSize + 1;
			}
		} catch (err) {
			error = err instanceof Error ? err.message : 'Failed to fetch workflows';
			workflows = [];
		} finally {
			loading = false;
		}
	}

	async function refresh(): Promise<void> {
		return fetch();
	}

	function setFilters(newFilters: Partial<WorkflowFilters>): void {
		filters = { ...filters, ...newFilters };
		page = 1; // Reset to first page on filter change
	}

	function clearFilters(): void {
		filters = { ...DEFAULT_FILTERS };
		page = 1;
	}

	function setPage(newPage: number): void {
		page = Math.max(1, newPage);
	}

	function setPageSize(size: number): void {
		pageSize = Math.max(10, Math.min(100, size));
		page = 1;
	}

	function setSortDesc(desc: boolean): void {
		sortDesc = desc;
	}

	function toggleSort(): void {
		sortDesc = !sortDesc;
	}

	function getPagination(): PaginationState {
		return createPaginationState({ limit: pageSize, offset: pageToOffset(page, pageSize) }, total);
	}

	function nextPage(): void {
		const pagination = getPagination();
		if (pagination.hasNext) {
			page = page + 1;
		}
	}

	function prevPage(): void {
		const pagination = getPagination();
		if (pagination.hasPrev) {
			page = page - 1;
		}
	}

	function hasActiveFilters(): boolean {
		return (
			filters.status !== null ||
			filters.workflowName.trim() !== '' ||
			filters.workflowIdPrefix.trim() !== '' ||
			filters.queueName.trim() !== '' ||
			filters.startTime !== null ||
			filters.endTime !== null
		);
	}

	return {
		get workflows() {
			return workflows;
		},

		get loading() {
			return loading;
		},

		get error() {
			return error;
		},

		get filters() {
			return filters;
		},

		get page() {
			return page;
		},

		get pageSize() {
			return pageSize;
		},

		get total() {
			return total;
		},

		get sortDesc() {
			return sortDesc;
		},

		get pagination() {
			return getPagination();
		},

		get hasActiveFilters() {
			return hasActiveFilters();
		},

		get isEmpty() {
			return !loading && workflows.length === 0;
		},

		fetch,
		refresh,
		setFilters,
		clearFilters,
		setPage,
		setPageSize,
		setSortDesc,
		toggleSort,
		nextPage,
		prevPage
	};
}

export const workflowsStore = createWorkflowsStore();
export default workflowsStore;
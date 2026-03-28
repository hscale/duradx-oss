/**
 * DuraDX Console Domain Types - Common
 *
 * Shared types used across the application
 */

// Pagination parameters
export interface PaginationParams {
	limit: number;
	offset: number;
}

// Pagination state for UI
export interface PaginationState {
	page: number;
	pageSize: number;
	total: number;
	totalPages: number;
	hasNext: boolean;
	hasPrev: boolean;
}

// Create pagination state from params and total
export function createPaginationState(
	params: PaginationParams,
	total: number
): PaginationState {
	const page = Math.floor(params.offset / params.limit) + 1;
	const totalPages = Math.ceil(total / params.limit);

	return {
		page,
		pageSize: params.limit,
		total,
		totalPages,
		hasNext: page < totalPages,
		hasPrev: page > 1
	};
}

// Calculate offset from page number
export function pageToOffset(page: number, pageSize: number): number {
	return (page - 1) * pageSize;
}

// Sort direction
export type SortDirection = 'asc' | 'desc';

// Sort parameters
export interface SortParams {
	field: string;
	direction: SortDirection;
}

// Loading state
export type LoadingState = 'idle' | 'loading' | 'success' | 'error';

// Async data wrapper
export interface AsyncData<T> {
	data: T | null;
	loading: boolean;
	error: string | null;
}

// Create initial async data state
export function createAsyncData<T>(initial: T | null = null): AsyncData<T> {
	return {
		data: initial,
		loading: false,
		error: null
	};
}

// Time range for filtering
export interface TimeRange {
	start: Date | null;
	end: Date | null;
}

// Toast notification type
export type ToastType = 'success' | 'error' | 'info' | 'warning';

// Toast notification
export interface Toast {
	id: string;
	type: ToastType;
	message: string;
	duration: number;
	dismissible: boolean;
}

// Health status
export type HealthStatus = 'healthy' | 'unhealthy' | 'unknown';

// System health state
export interface SystemHealth {
	status: HealthStatus;
	lastChecked: Date | null;
	error: string | null;
}

// Theme options
export type Theme = 'light' | 'dark' | 'system';

// App settings
export interface AppSettings {
	theme: Theme;
	apiEndpoint: string;
	refreshInterval: number;
	pageSize: number;
}

// Default app settings
export const DEFAULT_SETTINGS: AppSettings = {
	theme: 'system',
	apiEndpoint: (import.meta.env.VITE_API_ENDPOINT as string) || 'http://localhost:3001',
	refreshInterval: 0,
	pageSize: 50
};

// Keyboard shortcut definition
export interface KeyboardShortcut {
	key: string;
	ctrl?: boolean;
	shift?: boolean;
	alt?: boolean;
	description: string;
	action: () => void;
}

// Generate unique ID for toast/modal
export function generateId(): string {
	return `${Date.now()}-${Math.random().toString(36).slice(2, 11)}`;
}
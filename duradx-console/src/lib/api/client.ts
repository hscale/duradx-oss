/**
 * DuraDX Console API Client
 * 
 * HTTP client wrapper with error handling and retry logic
 */

export class ApiError extends Error {
	constructor(
		public status: number,
		public statusText: string,
		message: string
	) {
		super(message);
		this.name = 'ApiError';
	}

	get isNotFound(): boolean {
		return this.status === 404;
	}

	get isUnauthorized(): boolean {
		return this.status === 401;
	}

	get isForbidden(): boolean {
		return this.status === 403;
	}

	get isServerError(): boolean {
		return this.status >= 500;
	}

	get isNetworkError(): boolean {
		return this.status === 0;
	}
}

export interface RequestOptions extends Omit<RequestInit, 'body'> {
	body?: unknown;
	timeout?: number;
	retries?: number;
	retryDelay?: number;
}

const DEFAULT_TIMEOUT = 30000;
const DEFAULT_RETRIES = 0;
const DEFAULT_RETRY_DELAY = 1000;

let baseUrl = (import.meta.env.VITE_API_ENDPOINT as string) || 'http://localhost:3001';

export function setApiBaseUrl(url: string): void {
	if (url) {
		baseUrl = url.replace(/\/$/, '');
	}
}

export function getApiBaseUrl(): string {
	return baseUrl;
}

async function sleep(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}

async function fetchWithTimeout(
	url: string,
	options: RequestInit,
	timeout: number
): Promise<Response> {
	const controller = new AbortController();
	const timeoutId = setTimeout(() => controller.abort(), timeout);

	try {
		const response = await fetch(url, {
			...options,
			signal: controller.signal
		});
		return response;
	} finally {
		clearTimeout(timeoutId);
	}
}

export async function request<T>(
	endpoint: string,
	options: RequestOptions = {}
): Promise<T> {
	const {
		body,
		timeout = DEFAULT_TIMEOUT,
		retries = DEFAULT_RETRIES,
		retryDelay = DEFAULT_RETRY_DELAY,
		headers: customHeaders,
		...fetchOptions
	} = options;

	const url = `${baseUrl}${endpoint}`;

	const headers: HeadersInit = {
		'Content-Type': 'application/json',
		Accept: 'application/json',
		...customHeaders
	};

	const requestInit: RequestInit = {
		...fetchOptions,
		headers
	};

	if (body !== undefined) {
		requestInit.body = JSON.stringify(body);
	}

	let lastError: Error | null = null;
	const maxAttempts = retries + 1;

	for (let attempt = 1; attempt <= maxAttempts; attempt++) {
		try {
			const response = await fetchWithTimeout(url, requestInit, timeout);

			if (!response.ok) {
				let errorMessage: string;
				try {
					const errorBody = await response.text();
					errorMessage = errorBody || response.statusText;
				} catch {
					errorMessage = response.statusText;
				}

				throw new ApiError(response.status, response.statusText, errorMessage);
			}

			if (response.status === 204) {
				return undefined as T;
			}

			const contentType = response.headers.get('content-type');
			if (contentType?.includes('application/json')) {
				return await response.json();
			}

			return (await response.text()) as T;
		} catch (error) {
			if (error instanceof ApiError) {
				if (!error.isServerError || attempt === maxAttempts) {
					throw error;
				}
				lastError = error;
			} else if (error instanceof DOMException && error.name === 'AbortError') {
				throw new ApiError(0, 'Timeout', `Request timed out after ${timeout}ms`);
			} else if (error instanceof TypeError) {
				throw new ApiError(0, 'Network Error', 'Unable to connect to server');
			} else {
				throw error;
			}

			if (attempt < maxAttempts) {
				await sleep(retryDelay * attempt);
			}
		}
	}

	throw lastError ?? new ApiError(0, 'Unknown Error', 'Request failed');
}

export async function get<T>(endpoint: string, options?: RequestOptions): Promise<T> {
	return request<T>(endpoint, { ...options, method: 'GET' });
}

export async function post<T>(
	endpoint: string,
	body?: unknown,
	options?: RequestOptions
): Promise<T> {
	return request<T>(endpoint, { ...options, method: 'POST', body });
}

export async function put<T>(
	endpoint: string,
	body?: unknown,
	options?: RequestOptions
): Promise<T> {
	return request<T>(endpoint, { ...options, method: 'PUT', body });
}

export async function patch<T>(
	endpoint: string,
	body?: unknown,
	options?: RequestOptions
): Promise<T> {
	return request<T>(endpoint, { ...options, method: 'PATCH', body });
}

export async function del<T>(endpoint: string, options?: RequestOptions): Promise<T> {
	return request<T>(endpoint, { ...options, method: 'DELETE' });
}

export const api = {
	get,
	post,
	put,
	patch,
	delete: del,
	request,
	setBaseUrl: setApiBaseUrl,
	getBaseUrl: getApiBaseUrl
};

export default api;
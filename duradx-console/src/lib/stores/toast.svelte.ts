/**
 * DuraDX Console - Toast Store
 *
 * Toast notification management with auto-dismiss
 */

import type { Toast, ToastType } from '$types/common';
import { generateId } from '$types/common';

const DEFAULT_DURATION = 5000;
const MAX_TOASTS = 5;

function createToastStore() {
	let toasts = $state<Toast[]>([]);
	const timers = new Map<string, ReturnType<typeof setTimeout>>();

	function add(
		type: ToastType,
		message: string,
		options: { duration?: number; dismissible?: boolean } = {}
	): string {
		const id = generateId();
		const duration = options.duration ?? DEFAULT_DURATION;
		const dismissible = options.dismissible ?? true;

		const toast: Toast = {
			id,
			type,
			message,
			duration,
			dismissible
		};

		// Remove oldest if at max
		if (toasts.length >= MAX_TOASTS) {
			const oldest = toasts[0];
			dismiss(oldest.id);
		}

		toasts = [...toasts, toast];

		// Auto-dismiss after duration (if duration > 0)
		if (duration > 0) {
			const timer = setTimeout(() => dismiss(id), duration);
			timers.set(id, timer);
		}

		return id;
	}

	function dismiss(id: string): void {
		const timer = timers.get(id);
		if (timer) {
			clearTimeout(timer);
			timers.delete(id);
		}

		toasts = toasts.filter((t) => t.id !== id);
	}

	function clear(): void {
		for (const timer of timers.values()) {
			clearTimeout(timer);
		}
		timers.clear();
		toasts = [];
	}

	return {
		get toasts() {
			return toasts;
		},

		get count() {
			return toasts.length;
		},

		add,
		dismiss,
		clear,

		success(message: string, options?: { duration?: number; dismissible?: boolean }): string {
			return add('success', message, options);
		},

		error(message: string, options?: { duration?: number; dismissible?: boolean }): string {
			return add('error', message, { duration: 8000, ...options });
		},

		info(message: string, options?: { duration?: number; dismissible?: boolean }): string {
			return add('info', message, options);
		},

		warning(message: string, options?: { duration?: number; dismissible?: boolean }): string {
			return add('warning', message, { duration: 6000, ...options });
		}
	};
}

export const toastStore = createToastStore();
export default toastStore;
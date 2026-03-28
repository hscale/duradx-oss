/**
 * DuraDX Console - Settings Store
 *
 * Persistent settings with localStorage backup
 */

import { browser } from '$app/environment';
import type { AppSettings, Theme } from '$types/common';
import { DEFAULT_SETTINGS } from '$types/common';

const STORAGE_KEY = 'duradx-console-settings';

function loadFromStorage(): AppSettings {
	if (!browser) return DEFAULT_SETTINGS;

	try {
		const stored = localStorage.getItem(STORAGE_KEY);
		if (stored) {
			const parsed = JSON.parse(stored);
			// Don't overwrite defaults with empty/falsy values from old storage
			const merged = { ...DEFAULT_SETTINGS };
			for (const key of Object.keys(parsed) as (keyof AppSettings)[]) {
				if (parsed[key] !== '' && parsed[key] !== null && parsed[key] !== undefined) {
					(merged as Record<string, unknown>)[key] = parsed[key];
				}
			}
			return merged;
		}
	} catch {
		// Ignore parse errors
	}

	return DEFAULT_SETTINGS;
}

function saveToStorage(settings: AppSettings): void {
	if (!browser) return;

	try {
		localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
	} catch {
		// Ignore storage errors
	}
}

function createSettingsStore() {
	let settings = $state<AppSettings>(loadFromStorage());

	// Apply theme to document
	function applyTheme(theme: Theme): void {
		if (!browser) return;

		const root = document.documentElement;

		if (theme === 'system') {
			const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
			root.classList.toggle('dark', prefersDark);
		} else {
			root.classList.toggle('dark', theme === 'dark');
		}
	}

	// Initialize theme on load
	if (browser) {
		const initialTheme = settings.theme;
		applyTheme(initialTheme);

		// Listen for system theme changes
		window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
			if (settings.theme === 'system') {
				applyTheme('system');
			}
		});
	}

	return {
		get settings() {
			return settings;
		},

		get theme() {
			return settings.theme;
		},

		get apiEndpoint() {
			return settings.apiEndpoint;
		},

		get refreshInterval() {
			return settings.refreshInterval;
		},

		get pageSize() {
			return settings.pageSize;
		},

		setTheme(theme: Theme): void {
			settings = { ...settings, theme };
			applyTheme(theme);
			saveToStorage(settings);
		},

		setApiEndpoint(endpoint: string): void {
			settings = { ...settings, apiEndpoint: endpoint };
			saveToStorage(settings);
		},

		setRefreshInterval(interval: number): void {
			settings = { ...settings, refreshInterval: Math.max(0, interval) };
			saveToStorage(settings);
		},

		setPageSize(size: number): void {
			settings = { ...settings, pageSize: Math.max(10, Math.min(100, size)) };
			saveToStorage(settings);
		},

		update(partial: Partial<AppSettings>): void {
			settings = { ...settings, ...partial };
			if (partial.theme) {
				applyTheme(partial.theme);
			}
			saveToStorage(settings);
		},

		reset(): void {
			settings = { ...DEFAULT_SETTINGS };
			applyTheme(DEFAULT_SETTINGS.theme);
			saveToStorage(settings);
		}
	};
}

export const settingsStore = createSettingsStore();
export default settingsStore;
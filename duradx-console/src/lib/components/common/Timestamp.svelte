<script lang="ts">
	interface Props {
		date: Date | number | string | null | undefined;
		format?: 'relative' | 'absolute' | 'both';
		showTime?: boolean;
		compact?: boolean;
	}

	const {
		date,
		format = 'both',
		showTime = true,
		compact = false
	}: Props = $props();

	// Tick every 60s to force relative time recalculation
	let tick = $state(0);
	$effect(() => {
		const id = setInterval(() => { tick++; }, 60_000);
		return () => clearInterval(id);
	});

	const parsedDate = $derived(() => {
		if (!date) return null;
		if (date instanceof Date) return date;
		if (typeof date === 'number') return new Date(date);
		if (typeof date === 'string') return new Date(date);
		return null;
	});

	const isValid = $derived(() => {
		const d = parsedDate();
		return d && !isNaN(d.getTime());
	});

	function formatRelative(d: Date): string {
		const now = new Date();
		const diffMs = now.getTime() - d.getTime();
		const diffSeconds = Math.floor(diffMs / 1000);
		const diffMinutes = Math.floor(diffSeconds / 60);
		const diffHours = Math.floor(diffMinutes / 60);
		const diffDays = Math.floor(diffHours / 24);

		if (diffSeconds < 0) {
			return 'in the future';
		}

		if (diffSeconds < 60) {
			return diffSeconds <= 1 ? 'just now' : `${diffSeconds}s ago`;
		}

		if (diffMinutes < 60) {
			return `${diffMinutes}m ago`;
		}

		if (diffHours < 24) {
			return `${diffHours}h ago`;
		}

		if (diffDays < 7) {
			return `${diffDays}d ago`;
		}

		if (diffDays < 30) {
			const weeks = Math.floor(diffDays / 7);
			return `${weeks}w ago`;
		}

		if (diffDays < 365) {
			const months = Math.floor(diffDays / 30);
			return `${months}mo ago`;
		}

		const years = Math.floor(diffDays / 365);
		return `${years}y ago`;
	}

	function formatAbsolute(d: Date): string {
		const options: Intl.DateTimeFormatOptions = {
			year: 'numeric',
			month: compact ? 'short' : 'long',
			day: 'numeric'
		};

		if (showTime) {
			options.hour = '2-digit';
			options.minute = '2-digit';
			if (!compact) {
				options.second = '2-digit';
			}
		}

		return d.toLocaleString(undefined, options);
	}

	function formatISO(d: Date): string {
		return d.toISOString();
	}

	const relativeText = $derived(() => {
		// Reference tick so this re-derives every minute
		void tick;
		const d = parsedDate();
		return d ? formatRelative(d) : '';
	});

	const absoluteText = $derived(() => {
		const d = parsedDate();
		return d ? formatAbsolute(d) : '';
	});

	const isoText = $derived(() => {
		const d = parsedDate();
		return d ? formatISO(d) : '';
	});

	const displayText = $derived(() => {
		if (!isValid()) return '-';
		
		switch (format) {
			case 'relative':
				return relativeText();
			case 'absolute':
				return absoluteText();
			case 'both':
			default:
				return relativeText();
		}
	});

	const tooltipText = $derived(() => {
		if (!isValid()) return '';
		return absoluteText();
	});
</script>

{#if isValid()}
	<time
		datetime={isoText()}
		title={tooltipText()}
		class="text-gray-700 dark:text-gray-300 {compact ? 'text-xs' : 'text-sm'}"
	>
		{displayText()}
		{#if format === 'both' && !compact}
			<span class="text-gray-500 dark:text-gray-400">
				({absoluteText()})
			</span>
		{/if}
	</time>
{:else}
	<span class="text-gray-400 dark:text-gray-500 {compact ? 'text-xs' : 'text-sm'}">-</span>
{/if}
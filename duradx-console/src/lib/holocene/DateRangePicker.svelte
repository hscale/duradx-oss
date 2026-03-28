<script lang="ts">
	interface Props {
		from?: Date | null;
		to?: Date | null;
		label?: string;
		onchange?: (from: Date | null, to: Date | null) => void;
	}

	const { from = null, to = null, label, onchange }: Props = $props();

	function toInputValue(d: Date | null | undefined): string {
		if (!d) return '';
		// Format as YYYY-MM-DDTHH:mm for datetime-local input
		const pad = (n: number) => n.toString().padStart(2, '0');
		return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
	}

	function fromInputValue(s: string): Date | null {
		if (!s) return null;
		const d = new Date(s);
		return isNaN(d.getTime()) ? null : d;
	}

	let fromVal = $state(toInputValue(from));
	let toVal = $state(toInputValue(to));

	function handleFromChange(e: Event): void {
		fromVal = (e.target as HTMLInputElement).value;
		onchange?.(fromInputValue(fromVal), fromInputValue(toVal));
	}

	function handleToChange(e: Event): void {
		toVal = (e.target as HTMLInputElement).value;
		onchange?.(fromInputValue(fromVal), fromInputValue(toVal));
	}

	function clear(): void {
		fromVal = '';
		toVal = '';
		onchange?.(null, null);
	}

	const hasValue = $derived(fromVal !== '' || toVal !== '');
</script>

<div class="flex flex-col gap-1">
	{#if label}
		<span class="text-xs font-medium text-gray-600 dark:text-gray-400">{label}</span>
	{/if}
	<div class="flex items-center gap-2">
		<input
			type="datetime-local"
			value={fromVal}
			max={toVal || undefined}
			oninput={handleFromChange}
			placeholder="From"
			class="rounded-md border border-gray-200 bg-white px-2 py-1.5 text-xs text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-700 dark:bg-gray-800 dark:text-gray-100"
		/>
		<span class="text-xs text-gray-400">to</span>
		<input
			type="datetime-local"
			value={toVal}
			min={fromVal || undefined}
			oninput={handleToChange}
			placeholder="To"
			class="rounded-md border border-gray-200 bg-white px-2 py-1.5 text-xs text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-700 dark:bg-gray-800 dark:text-gray-100"
		/>
		{#if hasValue}
			<button
				type="button"
				onclick={clear}
				class="text-xs text-gray-400 hover:text-gray-600 dark:hover:text-gray-200"
				title="Clear date range"
			>
				<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
					<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
				</svg>
			</button>
		{/if}
	</div>
</div>

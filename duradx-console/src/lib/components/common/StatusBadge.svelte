<script lang="ts">
	import Badge from '$holocene/Badge.svelte';
	import type { WorkflowStatus } from '$api/types';
	import { STATUS_CONFIG } from '$api/types';

	interface Props {
		status: WorkflowStatus;
		size?: 'sm' | 'md' | 'lg';
		showDot?: boolean;
	}

	const { status, size = 'md', showDot = true }: Props = $props();

	const config = $derived(STATUS_CONFIG[status]);

	type BadgeVariant = 'default' | 'primary' | 'success' | 'warning' | 'error' | 'info';

	const statusToBadgeVariant: Record<WorkflowStatus, BadgeVariant> = {
		PENDING: 'default',
		ENQUEUED: 'primary',
		RUNNING: 'info',
		SUCCESS: 'success',
		ERROR: 'error',
		CANCELLED: 'warning',
		RETRYING: 'warning'
	};

	const variant = $derived(statusToBadgeVariant[status]);

	const dotColors: Record<WorkflowStatus, string> = {
		PENDING: 'bg-gray-400',
		ENQUEUED: 'bg-violet-400',
		RUNNING: 'bg-cyan-400 animate-pulse',
		SUCCESS: 'bg-green-400',
		ERROR: 'bg-red-400',
		CANCELLED: 'bg-orange-400',
		RETRYING: 'bg-yellow-400 animate-pulse'
	};

	const dotColor = $derived(dotColors[status]);
</script>

<Badge {variant} {size} rounded>
	{#if showDot}
		<span class="mr-1.5 h-2 w-2 rounded-full {dotColor}"></span>
	{/if}
	{config.label}
</Badge>
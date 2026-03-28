<script lang="ts">
	import { getStepTypesByCategory, STEP_CATEGORIES, type StepTypeInfo } from '../constants';

	let searchQuery = $state('');

	const categorized = getStepTypesByCategory();

	const filtered = $derived(() => {
		const q = searchQuery.toLowerCase().trim();
		if (!q) return categorized;

		const result = new Map<string, StepTypeInfo[]>();
		for (const [cat, items] of categorized) {
			const matches = items.filter(
				(i) =>
					i.label.toLowerCase().includes(q) ||
					i.description.toLowerCase().includes(q) ||
					i.type.toLowerCase().includes(q)
			);
			if (matches.length > 0) result.set(cat, matches);
		}
		return result;
	});

	function handleDragStart(event: DragEvent, info: StepTypeInfo) {
		if (!event.dataTransfer) return;
		event.dataTransfer.setData('application/builder-step-type', info.type);
		event.dataTransfer.effectAllowed = 'move';
	}
</script>

<div class="palette-panel">
	<!-- Search -->
	<div class="palette-search">
		<svg class="search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
			<path d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" />
		</svg>
		<input
			type="text"
			placeholder="Search steps..."
			bind:value={searchQuery}
			class="search-input"
		/>
	</div>

	<!-- Categories -->
	<div class="palette-categories">
		{#each [...filtered()] as [category, items]}
			<div class="category-group">
				<div class="category-label">{STEP_CATEGORIES[category as keyof typeof STEP_CATEGORIES]?.label ?? category}</div>
				<div class="category-items">
					{#each items as info}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div
							class="palette-item"
							draggable="true"
							ondragstart={(e) => handleDragStart(e, info)}
							role="button"
							tabindex="0"
						>
							<div class="item-icon" style="background: {info.colorHex}15; color: {info.colorHex};">
								<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
									<path d={info.icon} />
								</svg>
							</div>
							<div class="item-text">
								<div class="item-label">{info.label}</div>
								<div class="item-desc">{info.description}</div>
							</div>
						</div>
					{/each}
				</div>
			</div>
		{/each}
	</div>
</div>

<style>
	.palette-panel {
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow: hidden;
	}

	.palette-search {
		position: relative;
		padding: 12px;
		border-bottom: 1px solid var(--color-border);
	}

	.search-icon {
		position: absolute;
		left: 22px;
		top: 50%;
		transform: translateY(-50%);
		width: 16px;
		height: 16px;
		color: var(--color-text-muted);
	}

	.search-input {
		width: 100%;
		padding: 8px 12px 8px 36px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
		transition: border-color 200ms;
	}

	.search-input:focus {
		border-color: var(--duradx-primary);
	}

	.search-input::placeholder {
		color: var(--color-text-muted);
	}

	.palette-categories {
		flex: 1;
		overflow-y: auto;
		padding: 8px 12px 12px;
	}

	.category-group {
		margin-bottom: 16px;
	}

	.category-label {
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--color-text-muted);
		padding: 4px 0 8px;
	}

	.category-items {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.palette-item {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 10px;
		border-radius: 10px;
		cursor: grab;
		transition: background-color 150ms;
		user-select: none;
	}

	.palette-item:hover {
		background: var(--color-bg-tertiary);
	}

	.palette-item:active {
		cursor: grabbing;
		opacity: 0.7;
	}

	.item-icon {
		flex-shrink: 0;
		width: 32px;
		height: 32px;
		border-radius: 8px;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.item-text {
		flex: 1;
		min-width: 0;
	}

	.item-label {
		font-size: 13px;
		font-weight: 500;
		color: var(--color-text-primary);
	}

	.item-desc {
		font-size: 11px;
		color: var(--color-text-muted);
		margin-top: 1px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>

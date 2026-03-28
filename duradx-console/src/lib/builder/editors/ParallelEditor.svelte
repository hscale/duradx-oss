<script lang="ts">
	import type { ParallelConfig } from '../types';

	interface Props {
		config: ParallelConfig;
		onchange: (config: ParallelConfig) => void;
	}

	const { config, onchange }: Props = $props();

	function toggleWaitAll() {
		onchange({ ...config, waitAll: !config.waitAll });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Execution Mode</label>
		<div class="toggle-group">
			<button
				type="button"
				class="toggle-btn {config.waitAll ? 'toggle-active' : ''}"
				onclick={() => onchange({ ...config, waitAll: true })}
			>
				<svg class="h-3.5 w-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M9 12l2 2 4-4" />
				</svg>
				Wait All
			</button>
			<button
				type="button"
				class="toggle-btn {!config.waitAll ? 'toggle-active' : ''}"
				onclick={() => onchange({ ...config, waitAll: false })}
			>
				<svg class="h-3.5 w-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M13 10V3L4 14h7v7l9-11h-7z" />
				</svg>
				First Wins
			</button>
		</div>
		<span class="editor-hint">
			{config.waitAll
				? 'All branches must complete before continuing'
				: 'Continue as soon as any branch completes'}
		</span>
	</div>

	<div class="branch-info">
		<div class="info-header">
			<svg class="h-4 w-4 text-purple-500" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z" />
			</svg>
			<span>How to use</span>
		</div>
		<p class="info-text">Connect each branch output (3 handles at bottom) to the first node of each parallel branch. All branches converge at the next node after this parallel block.</p>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-hint { font-size: 11px; color: var(--color-text-muted); }

	.toggle-group { display: flex; gap: 4px; }
	.toggle-btn {
		flex: 1; display: flex; align-items: center; justify-content: center; gap: 5px;
		padding: 8px 12px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-secondary); font-size: 12px; font-weight: 500;
		cursor: pointer; transition: all 150ms;
	}
	.toggle-active {
		background: #a855f7; color: white; border-color: #a855f7;
	}

	.branch-info {
		padding: 10px 12px;
		border-radius: 10px;
		background: var(--color-bg-tertiary);
	}

	.info-header {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		font-weight: 600;
		color: var(--color-text-primary);
		margin-bottom: 6px;
	}

	.info-text {
		font-size: 11px;
		color: var(--color-text-muted);
		line-height: 1.4;
		margin: 0;
	}
</style>

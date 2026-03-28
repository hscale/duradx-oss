<script lang="ts">
	import { chatStore } from '../store/chat-store.svelte';

	let keyInput = $state('');
	let showKey = $state(false);

	function handleSave() {
		const trimmed = keyInput.trim();
		if (trimmed) {
			chatStore.setApiKey(trimmed);
			keyInput = '';
		}
	}

	function handleRemove() {
		chatStore.setApiKey('');
	}

	function handleKeydown(e: KeyboardEvent) {
		if (e.key === 'Enter') handleSave();
	}
</script>

<div class="setup-panel">
	{#if chatStore.hasApiKey}
		<!-- Key configured -->
		<div class="setup-configured">
			<div class="configured-icon">
				<svg class="h-5 w-5 text-green-500" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
				</svg>
			</div>
			<div class="configured-text">
				<span class="configured-label">API Key configured</span>
				<span class="configured-key">{chatStore.maskedApiKey}</span>
			</div>
			<button class="remove-btn" onclick={handleRemove} title="Remove API key">
				<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M6 18L18 6M6 6l12 12" />
				</svg>
			</button>
		</div>
	{:else}
		<!-- Setup form -->
		<div class="setup-hero">
			<div class="hero-icon">
				<svg class="h-10 w-10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
					<path d="M15 7a2 2 0 012 2m4 0a6 6 0 01-7.743 5.743L11 17H9v2H7v2H4a1 1 0 01-1-1v-2.586a1 1 0 01.293-.707l5.964-5.964A6 6 0 1121 9z" />
				</svg>
			</div>
			<h3 class="hero-title">Connect AI Assistant</h3>
			<p class="hero-desc">Enter your Anthropic API key to enable the AI workflow builder</p>
		</div>

		<div class="setup-form">
			<div class="input-group">
				<input
					type={showKey ? 'text' : 'password'}
					bind:value={keyInput}
					onkeydown={handleKeydown}
					class="key-input"
					placeholder="sk-ant-..."
					spellcheck="false"
					autocomplete="off"
				/>
				<button
					class="toggle-vis"
					onclick={() => showKey = !showKey}
					title={showKey ? 'Hide' : 'Show'}
				>
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						{#if showKey}
							<path d="M13.875 18.825A10.05 10.05 0 0112 19c-4.478 0-8.268-2.943-9.543-7a9.97 9.97 0 011.563-3.029m5.858.908a3 3 0 114.243 4.243M9.878 9.878l4.242 4.242M9.88 9.88l-3.29-3.29m7.532 7.532l3.29 3.29M3 3l3.59 3.59m0 0A9.953 9.953 0 0112 5c4.478 0 8.268 2.943 9.543 7a10.025 10.025 0 01-4.132 5.411m0 0L21 21" />
						{:else}
							<path d="M15 12a3 3 0 11-6 0 3 3 0 016 0z" />
							<path d="M2.458 12C3.732 7.943 7.523 5 12 5c4.478 0 8.268 2.943 9.542 7-1.274 4.057-5.064 7-9.542 7-4.477 0-8.268-2.943-9.542-7z" />
						{/if}
					</svg>
				</button>
			</div>
			<button
				class="save-btn"
				onclick={handleSave}
				disabled={!keyInput.trim()}
			>
				Save & Connect
			</button>
		</div>

		<p class="setup-hint">
			Your key is stored locally in your browser. Default provider: Movan Azure OpenAI Proxy.
		</p>
	{/if}
</div>

<style>
	.setup-panel {
		padding: 16px;
	}

	/* Configured state */
	.setup-configured {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px 12px;
		border-radius: 10px;
		background: rgba(16, 185, 129, 0.06);
		border: 1px solid rgba(16, 185, 129, 0.15);
	}

	.configured-icon {
		flex-shrink: 0;
	}

	.configured-text {
		flex: 1;
		display: flex;
		flex-direction: column;
	}

	.configured-label {
		font-size: 12px;
		font-weight: 600;
		color: var(--color-text-primary);
	}

	.configured-key {
		font-size: 11px;
		font-family: var(--duradx-font-code);
		color: var(--color-text-muted);
	}

	.remove-btn {
		padding: 4px;
		border: none;
		background: transparent;
		color: var(--color-text-muted);
		cursor: pointer;
		border-radius: 6px;
	}

	.remove-btn:hover {
		background: rgba(239, 68, 68, 0.1);
		color: #ef4444;
	}

	/* Setup form */
	.setup-hero {
		text-align: center;
		padding: 24px 0 20px;
	}

	.hero-icon {
		display: inline-flex;
		color: var(--color-text-muted);
		opacity: 0.5;
		margin-bottom: 12px;
	}

	.hero-title {
		font-size: 16px;
		font-weight: 600;
		color: var(--color-text-primary);
		margin-bottom: 6px;
	}

	.hero-desc {
		font-size: 13px;
		color: var(--color-text-muted);
		line-height: 1.4;
	}

	.setup-form {
		display: flex;
		flex-direction: column;
		gap: 8px;
		margin-top: 16px;
	}

	.input-group {
		display: flex;
		gap: 4px;
	}

	.key-input {
		flex: 1;
		padding: 8px 12px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		font-family: var(--duradx-font-code);
		outline: none;
	}

	.key-input:focus {
		border-color: var(--duradx-primary);
	}

	.toggle-vis {
		padding: 8px;
		border-radius: 8px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-muted);
		cursor: pointer;
	}

	.toggle-vis:hover {
		color: var(--color-text-primary);
	}

	.save-btn {
		padding: 10px 16px;
		border-radius: 10px;
		border: none;
		background: var(--duradx-primary);
		color: white;
		font-size: 13px;
		font-weight: 600;
		cursor: pointer;
		transition: background 150ms;
	}

	.save-btn:hover:not(:disabled) {
		background: var(--duradx-primary-dark, #5b21b6);
	}

	.save-btn:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}

	.setup-hint {
		margin-top: 12px;
		font-size: 11px;
		color: var(--color-text-muted);
		text-align: center;
		line-height: 1.4;
	}

	.setup-hint a {
		color: var(--duradx-primary);
		text-decoration: none;
	}

	.setup-hint a:hover {
		text-decoration: underline;
	}
</style>

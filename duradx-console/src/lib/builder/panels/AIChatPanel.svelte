<script lang="ts">
	import { chatStore } from '../store/chat-store.svelte';
	import { builderStore } from '../store/builder-store.svelte';
	import { validationStore } from '../store/validation-store.svelte';
	import { serializeToJson } from '../serialization/serializer';
	import { runAgent } from '../ai/agent';
	import { DEFAULT_AGENT_CONFIG } from '../ai/types';
	import type { AgentContext } from '../ai/types';
	import ToolCallCard from './ToolCallCard.svelte';
	import APIKeySetup from './APIKeySetup.svelte';

	let inputText = $state('');
	let messagesEl: HTMLDivElement | undefined = $state();

	// Auto-scroll to bottom on new messages
	$effect(() => {
		if (chatStore.messages.length > 0 && messagesEl) {
			requestAnimationFrame(() => {
				messagesEl?.scrollTo({ top: messagesEl.scrollHeight, behavior: 'smooth' });
			});
		}
	});

	function buildContext(): AgentContext {
		return {
			workflowJson: builderStore.nodes.length > 0 ? serializeToJson(builderStore.state) : '{}',
			validationIssues: validationStore.issues.map(
				(i) => `[${i.severity}] ${i.message}${i.nodeId ? ` (node: ${i.nodeId})` : ''}`
			),
			nodeCount: builderStore.nodes.length,
			edgeCount: builderStore.edges.length
		};
	}

	async function handleSend() {
		const text = inputText.trim();
		if (!text || chatStore.isStreaming) return;

		inputText = '';

		const context = buildContext();
		await runAgent(text, context, {
			apiKey: chatStore.apiKey,
			...DEFAULT_AGENT_CONFIG
		});
	}

	function handleKeydown(e: KeyboardEvent) {
		if (e.key === 'Enter' && !e.shiftKey) {
			e.preventDefault();
			handleSend();
		}
	}

	const suggestions = [
		'Create an order processing workflow',
		'Add error handling to all steps',
		'Fix validation errors',
		'Explain this workflow'
	];

	function handleSuggestion(text: string) {
		inputText = text;
		handleSend();
	}
</script>

<div class="chat-panel">
	{#if !chatStore.hasApiKey}
		<APIKeySetup />
	{:else}
		<!-- Messages area -->
		<div class="messages-area" bind:this={messagesEl}>
			{#if chatStore.messages.length === 0}
				<!-- Welcome state -->
				<div class="welcome">
					<div class="welcome-icon">
						<svg class="h-10 w-10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
							<path d="M9.813 15.904L9 18.75l-.813-2.846a4.5 4.5 0 00-3.09-3.09L2.25 12l2.846-.813a4.5 4.5 0 003.09-3.09L9 5.25l.813 2.846a4.5 4.5 0 003.09 3.09L15.75 12l-2.846.813a4.5 4.5 0 00-3.09 3.09zM18.259 8.715L18 9.75l-.259-1.035a3.375 3.375 0 00-2.455-2.456L14.25 6l1.036-.259a3.375 3.375 0 002.455-2.456L18 2.25l.259 1.035a3.375 3.375 0 002.455 2.456L21.75 6l-1.036.259a3.375 3.375 0 00-2.455 2.456zM16.894 20.567L16.5 21.75l-.394-1.183a2.25 2.25 0 00-1.423-1.423L13.5 18.75l1.183-.394a2.25 2.25 0 001.423-1.423l.394-1.183.394 1.183a2.25 2.25 0 001.423 1.423l1.183.394-1.183.394a2.25 2.25 0 00-1.423 1.423z" />
						</svg>
					</div>
					<h3 class="welcome-title">AI Workflow Assistant</h3>
					<p class="welcome-desc">Describe a workflow and I'll build it for you</p>

					<div class="suggestions">
						{#each suggestions as suggestion}
							<button class="suggestion-btn" onclick={() => handleSuggestion(suggestion)}>
								{suggestion}
							</button>
						{/each}
					</div>
				</div>
			{:else}
				<!-- Message list -->
				{#each chatStore.messages as message}
					<div class="message message-{message.role}">
						{#if message.role === 'user'}
							<div class="msg-avatar msg-avatar-user">
								<svg class="h-4 w-4" viewBox="0 0 24 24" fill="currentColor">
									<path d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm0 3c1.66 0 3 1.34 3 3s-1.34 3-3 3-3-1.34-3-3 1.34-3 3-3zm0 14.2c-2.5 0-4.71-1.28-6-3.22.03-1.99 4-3.08 6-3.08 1.99 0 5.97 1.09 6 3.08-1.29 1.94-3.5 3.22-6 3.22z" />
								</svg>
							</div>
						{:else}
							<div class="msg-avatar msg-avatar-ai">
								<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
									<path d="M9.813 15.904L9 18.75l-.813-2.846a4.5 4.5 0 00-3.09-3.09L2.25 12l2.846-.813a4.5 4.5 0 003.09-3.09L9 5.25l.813 2.846a4.5 4.5 0 003.09 3.09L15.75 12" />
								</svg>
							</div>
						{/if}

						<div class="msg-body">
							{#if message.content}
								<div class="msg-text">{message.content}</div>
							{/if}

							{#if message.toolCalls}
								{#each message.toolCalls as toolCall}
									<ToolCallCard {toolCall} />
								{/each}
							{/if}

							{#if message.role === 'assistant' && chatStore.isStreaming && message === chatStore.messages[chatStore.messages.length - 1]}
								{#if !message.content && !message.toolCalls?.length}
									<div class="typing-indicator">
										<span></span><span></span><span></span>
									</div>
								{/if}
							{/if}
						</div>
					</div>
				{/each}
			{/if}
		</div>

		<!-- Error banner -->
		{#if chatStore.error}
			<div class="error-banner">
				<svg class="h-4 w-4 flex-shrink-0" viewBox="0 0 24 24" fill="currentColor">
					<path d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-2 15l-5-5 1.41-1.41L10 14.17l7.59-7.59L19 8l-9 9z" />
				</svg>
				<span>{chatStore.error}</span>
			</div>
		{/if}

		<!-- Input area -->
		<div class="input-area">
			<div class="input-wrapper">
				<textarea
					bind:value={inputText}
					onkeydown={handleKeydown}
					class="chat-input"
					placeholder="Describe a workflow or ask for changes..."
					rows="1"
					disabled={chatStore.isStreaming}
				></textarea>
				<button
					class="send-btn"
					onclick={handleSend}
					disabled={!inputText.trim() || chatStore.isStreaming}
					title="Send (Enter)"
				>
					{#if chatStore.isStreaming}
						<svg class="h-4 w-4 animate-spin" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
							<path d="M12 2v4m0 12v4m10-10h-4M6 12H2m15.364-6.364l-2.828 2.828M9.464 14.536l-2.828 2.828m12.728 0l-2.828-2.828M9.464 9.464L6.636 6.636" />
						</svg>
					{:else}
						<svg class="h-4 w-4" viewBox="0 0 24 24" fill="currentColor">
							<path d="M2.01 21L23 12 2.01 3 2 10l15 2-15 2z" />
						</svg>
					{/if}
				</button>
			</div>
			<div class="input-footer">
				<button class="footer-btn" onclick={() => chatStore.clearMessages()} title="Clear chat">
					Clear
				</button>
				<span class="footer-info">{chatStore.maskedApiKey}</span>
			</div>
		</div>
	{/if}
</div>

<style>
	.chat-panel {
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow: hidden;
	}

	/* Messages */
	.messages-area {
		flex: 1;
		overflow-y: auto;
		padding: 12px;
	}

	.welcome {
		display: flex;
		flex-direction: column;
		align-items: center;
		text-align: center;
		padding: 32px 16px;
	}

	.welcome-icon {
		color: var(--duradx-primary);
		opacity: 0.6;
		margin-bottom: 12px;
	}

	.welcome-title {
		font-size: 16px;
		font-weight: 600;
		color: var(--color-text-primary);
		margin-bottom: 4px;
	}

	.welcome-desc {
		font-size: 13px;
		color: var(--color-text-muted);
		margin-bottom: 20px;
	}

	.suggestions {
		display: flex;
		flex-direction: column;
		gap: 6px;
		width: 100%;
	}

	.suggestion-btn {
		padding: 8px 12px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-secondary);
		font-size: 12px;
		cursor: pointer;
		text-align: left;
		transition: all 150ms;
	}

	.suggestion-btn:hover {
		border-color: var(--duradx-primary);
		color: var(--duradx-primary);
		background: rgba(124, 58, 237, 0.04);
	}

	/* Messages */
	.message {
		display: flex;
		gap: 8px;
		margin-bottom: 16px;
	}

	.msg-avatar {
		flex-shrink: 0;
		width: 26px;
		height: 26px;
		border-radius: 50%;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.msg-avatar-user {
		background: var(--color-bg-tertiary);
		color: var(--color-text-secondary);
	}

	.msg-avatar-ai {
		background: rgba(124, 58, 237, 0.1);
		color: var(--duradx-primary);
	}

	.msg-body {
		flex: 1;
		min-width: 0;
	}

	.msg-text {
		font-size: 13px;
		line-height: 1.5;
		color: var(--color-text-primary);
		white-space: pre-wrap;
		word-break: break-word;
	}

	.message-user .msg-text {
		font-weight: 500;
	}

	/* Typing indicator */
	.typing-indicator {
		display: flex;
		gap: 4px;
		padding: 8px 0;
	}

	.typing-indicator span {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--color-text-muted);
		animation: typing-bounce 1.4s infinite;
	}

	.typing-indicator span:nth-child(2) {
		animation-delay: 0.2s;
	}

	.typing-indicator span:nth-child(3) {
		animation-delay: 0.4s;
	}

	@keyframes typing-bounce {
		0%, 60%, 100% { opacity: 0.3; transform: translateY(0); }
		30% { opacity: 1; transform: translateY(-4px); }
	}

	/* Error */
	.error-banner {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 12px;
		margin: 0 12px;
		border-radius: 8px;
		background: rgba(239, 68, 68, 0.08);
		color: #dc2626;
		font-size: 12px;
	}

	:global(.dark) .error-banner {
		color: #f87171;
	}

	/* Input */
	.input-area {
		border-top: 1px solid var(--color-border);
		padding: 10px 12px 8px;
	}

	.input-wrapper {
		display: flex;
		gap: 6px;
		align-items: flex-end;
	}

	.chat-input {
		flex: 1;
		padding: 8px 12px;
		border-radius: 12px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		font-family: inherit;
		outline: none;
		resize: none;
		max-height: 120px;
		transition: border-color 200ms;
	}

	.chat-input:focus {
		border-color: var(--duradx-primary);
	}

	.chat-input:disabled {
		opacity: 0.6;
	}

	.chat-input::placeholder {
		color: var(--color-text-muted);
	}

	.send-btn {
		flex-shrink: 0;
		width: 36px;
		height: 36px;
		border-radius: 10px;
		border: none;
		background: var(--duradx-primary);
		color: white;
		cursor: pointer;
		display: flex;
		align-items: center;
		justify-content: center;
		transition: background 150ms;
	}

	.send-btn:hover:not(:disabled) {
		background: var(--duradx-primary-dark, #5b21b6);
	}

	.send-btn:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}

	.input-footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-top: 6px;
		padding: 0 2px;
	}

	.footer-btn {
		border: none;
		background: transparent;
		color: var(--color-text-muted);
		font-size: 11px;
		cursor: pointer;
		padding: 2px 4px;
		border-radius: 4px;
	}

	.footer-btn:hover {
		color: var(--color-text-secondary);
		background: var(--color-bg-tertiary);
	}

	.footer-info {
		font-size: 10px;
		color: var(--color-text-muted);
		font-family: var(--duradx-font-code);
	}
</style>

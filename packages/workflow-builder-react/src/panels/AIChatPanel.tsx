import React, { useState, useRef, useEffect } from 'react';
import { useChatStore } from '../store/chat-store';
import { runAgent, buildAgentContext } from '../ai/agent';
import { DEFAULT_AGENT_CONFIG } from '../ai/types';
import type { ChatMessage } from '../ai/types';
import APIKeySetup from './APIKeySetup';
import ToolCallCard from './ToolCallCard';

import { STEP_TYPE_REGISTRY } from '../constants';

/** Dynamic suggestions based on registered node types */
function getSuggestions(): string[] {
	const types = Object.keys(STEP_TYPE_REGISTRY);
	const hasAI = types.some(t => t.startsWith('ai-'));
	if (hasAI) {
		return [
			'Add an AI image generation node',
			'Create a video generation workflow',
			'Add a text-to-speech node',
			'Validate my workflow',
		];
	}
	return [
		'Add an HTTP call step',
		'Create a retry workflow',
		'Add error handling',
		'Validate my workflow',
	];
}

const styles = {
	container: {
		display: 'flex',
		flexDirection: 'column' as const,
		height: '100%',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
	},
	header: {
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'space-between',
		padding: '10px 16px',
		borderBottom: '1px solid var(--color-border)',
	},
	headerTitle: {
		fontSize: '14px',
		fontWeight: 600,
		display: 'flex',
		alignItems: 'center',
		gap: '8px',
	},
	headerActions: {
		display: 'flex',
		alignItems: 'center',
		gap: '8px',
	},
	maskedKey: {
		fontSize: '11px',
		fontFamily: 'var(--duradx-font-code)',
		opacity: 0.4,
	},
	clearBtn: {
		background: 'transparent',
		border: '1px solid var(--color-border)',
		borderRadius: '6px',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		padding: '4px 8px',
		fontSize: '11px',
		opacity: 0.6,
	},
	messages: {
		flex: 1,
		overflowY: 'auto' as const,
		padding: '16px',
	},
	emptyState: {
		display: 'flex',
		flexDirection: 'column' as const,
		alignItems: 'center',
		justifyContent: 'center',
		height: '100%',
		gap: '16px',
		opacity: 0.5,
	},
	emptyText: {
		fontSize: '13px',
		textAlign: 'center' as const,
	},
	suggestions: {
		display: 'flex',
		flexWrap: 'wrap' as const,
		gap: '6px',
		justifyContent: 'center',
		maxWidth: '300px',
	},
	suggestionBtn: {
		padding: '6px 12px',
		borderRadius: '16px',
		border: '1px solid var(--color-border)',
		background: 'transparent',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		fontSize: '12px',
		transition: 'background 0.15s',
	},
	message: {
		display: 'flex',
		gap: '10px',
		marginBottom: '16px',
	},
	avatar: {
		width: '28px',
		height: '28px',
		borderRadius: '50%',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		flexShrink: 0,
		fontSize: '13px',
	},
	userAvatar: {
		background: 'var(--duradx-primary, #8b5cf6)' + '30',
		color: 'var(--duradx-primary, #8b5cf6)',
	},
	aiAvatar: {
		background: 'rgba(16,185,129,0.15)',
		color: '#10b981',
	},
	messageContent: {
		flex: 1,
		minWidth: 0,
	},
	messageRole: {
		fontSize: '11px',
		fontWeight: 600,
		opacity: 0.5,
		marginBottom: '4px',
	},
	messageText: {
		fontSize: '13px',
		lineHeight: 1.6,
		whiteSpace: 'pre-wrap' as const,
		wordBreak: 'break-word' as const,
	},
	typingIndicator: {
		display: 'flex',
		gap: '4px',
		padding: '8px 0',
	},
	typingDot: {
		width: '6px',
		height: '6px',
		borderRadius: '50%',
		background: 'var(--color-text-primary)',
		opacity: 0.3,
	},
	errorBanner: {
		margin: '0 16px 8px',
		padding: '8px 12px',
		borderRadius: '8px',
		background: 'rgba(239,68,68,0.1)',
		color: '#ef4444',
		fontSize: '12px',
		display: 'flex',
		alignItems: 'center',
		gap: '6px',
	},
	inputArea: {
		padding: '12px 16px',
		borderTop: '1px solid var(--color-border)',
		display: 'flex',
		gap: '8px',
		alignItems: 'flex-end',
	},
	textarea: {
		flex: 1,
		padding: '8px 12px',
		border: '1px solid var(--color-border)',
		borderRadius: '8px',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		fontSize: '13px',
		fontFamily: 'inherit',
		resize: 'none' as const,
		outline: 'none',
		maxHeight: '120px',
		minHeight: '36px',
		lineHeight: 1.5,
		boxSizing: 'border-box' as const,
	},
	sendBtn: {
		width: '36px',
		height: '36px',
		borderRadius: '8px',
		border: 'none',
		background: 'var(--duradx-primary, #8b5cf6)',
		color: '#fff',
		cursor: 'pointer',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		flexShrink: 0,
	},
	sendBtnDisabled: {
		opacity: 0.4,
		cursor: 'not-allowed',
	},
};

// Inline keyframes for bouncing dots
const bouncingKeyframes = `
@keyframes ai-chat-bounce {
	0%, 80%, 100% { transform: translateY(0); }
	40% { transform: translateY(-4px); }
}
`;

function TypingIndicator() {
	return (
		<>
			<style>{bouncingKeyframes}</style>
			<div style={styles.typingIndicator}>
				{[0, 1, 2].map((i) => (
					<div
						key={i}
						style={{
							...styles.typingDot,
							animation: `ai-chat-bounce 1.2s infinite`,
							animationDelay: `${i * 0.15}s`,
						}}
					/>
				))}
			</div>
		</>
	);
}

function MessageBubble({ msg }: { msg: ChatMessage }) {
	const isUser = msg.role === 'user';
	return (
		<div style={styles.message}>
			<div style={{ ...styles.avatar, ...(isUser ? styles.userAvatar : styles.aiAvatar) }}>
				{isUser ? (
					<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d="M20 21v-2a4 4 0 00-4-4H8a4 4 0 00-4 4v2" />
						<circle cx="12" cy="7" r="4" />
					</svg>
				) : (
					<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d="M12 3l1.5 4.5L18 9l-4.5 1.5L12 15l-1.5-4.5L6 9l4.5-1.5L12 3z" />
						<path d="M18 15l.5 1.5L20 17l-1.5.5L18 19l-.5-1.5L16 17l1.5-.5L18 15z" />
					</svg>
				)}
			</div>
			<div style={styles.messageContent}>
				<div style={styles.messageRole}>{isUser ? 'You' : 'AI Assistant'}</div>
				{msg.content && <div style={styles.messageText}>{msg.content}</div>}
				{msg.toolCalls?.map((tc) => (
					<ToolCallCard key={tc.id} toolCall={tc} />
				))}
			</div>
		</div>
	);
}

export default function AIChatPanel() {
	const {
		messages, isStreaming, error, hasApiKey, maskedApiKey, apiKey,
		clearMessages, setError,
	} = useChatStore();
	const [input, setInput] = useState('');
	const messagesEndRef = useRef<HTMLDivElement>(null);
	const textareaRef = useRef<HTMLTextAreaElement>(null);

	useEffect(() => {
		messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
	}, [messages]);

	if (!hasApiKey) {
		return (
			<div style={styles.container}>
				<APIKeySetup />
			</div>
		);
	}

	const handleSend = async (text?: string) => {
		const msg = (text || input).trim();
		if (!msg || isStreaming) return;
		setInput('');
		if (textareaRef.current) textareaRef.current.style.height = '36px';

		const context = buildAgentContext();
		const config = { ...DEFAULT_AGENT_CONFIG, apiKey };
		try {
			await runAgent(msg, context, config);
		} catch {
			// error is handled inside runAgent
		}
	};

	const handleKeyDown = (e: React.KeyboardEvent) => {
		if (e.key === 'Enter' && !e.shiftKey) {
			e.preventDefault();
			handleSend();
		}
	};

	const handleInput = (e: React.ChangeEvent<HTMLTextAreaElement>) => {
		setInput(e.target.value);
		const el = e.target;
		el.style.height = '36px';
		el.style.height = Math.min(el.scrollHeight, 120) + 'px';
	};

	const canSend = input.trim().length > 0 && !isStreaming;
	const showTyping = isStreaming && messages.length > 0 && messages[messages.length - 1]?.role === 'assistant' && !messages[messages.length - 1]?.content;

	return (
		<div style={styles.container}>
			<div style={styles.header}>
				<div style={styles.headerTitle}>
					<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d="M12 3l1.5 4.5L18 9l-4.5 1.5L12 15l-1.5-4.5L6 9l4.5-1.5L12 3z" />
					</svg>
					AI Assistant
				</div>
				<div style={styles.headerActions}>
					<span style={styles.maskedKey}>{maskedApiKey}</span>
					{messages.length > 0 && (
						<button style={styles.clearBtn} onClick={clearMessages}>Clear</button>
					)}
				</div>
			</div>

			{error && (
				<div style={styles.errorBanner}>
					<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
						<circle cx="12" cy="12" r="10" />
						<line x1="15" y1="9" x2="9" y2="15" />
						<line x1="9" y1="9" x2="15" y2="15" />
					</svg>
					{error}
					<button
						onClick={() => setError(null)}
						style={{ marginLeft: 'auto', background: 'transparent', border: 'none', color: '#ef4444', cursor: 'pointer', fontSize: '11px' }}
					>
						Dismiss
					</button>
				</div>
			)}

			<div style={styles.messages}>
				{messages.length === 0 ? (
					<div style={styles.emptyState}>
						<svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
							<path d="M21 15a2 2 0 01-2 2H7l-4 4V5a2 2 0 012-2h14a2 2 0 012 2z" />
						</svg>
						<div style={styles.emptyText}>
							Ask me to help build your workflow.<br />Try one of these:
						</div>
						<div style={styles.suggestions}>
							{getSuggestions().map((s) => (
								<button
									key={s}
									style={styles.suggestionBtn}
									onClick={() => handleSend(s)}
								>
									{s}
								</button>
							))}
						</div>
					</div>
				) : (
					<>
						{messages.map((msg) => (
							<MessageBubble key={msg.id} msg={msg} />
						))}
						{showTyping && (
							<div style={styles.message}>
								<div style={{ ...styles.avatar, ...styles.aiAvatar }}>
									<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
										<path d="M12 3l1.5 4.5L18 9l-4.5 1.5L12 15l-1.5-4.5L6 9l4.5-1.5L12 3z" />
									</svg>
								</div>
								<div style={styles.messageContent}>
									<div style={styles.messageRole}>AI Assistant</div>
									<TypingIndicator />
								</div>
							</div>
						)}
						<div ref={messagesEndRef} />
					</>
				)}
			</div>

			<div style={styles.inputArea}>
				<textarea
					ref={textareaRef}
					style={styles.textarea}
					placeholder="Ask something..."
					value={input}
					onChange={handleInput}
					onKeyDown={handleKeyDown}
					rows={1}
				/>
				<button
					style={{ ...styles.sendBtn, ...(canSend ? {} : styles.sendBtnDisabled) }}
					disabled={!canSend}
					onClick={() => handleSend()}
				>
					<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<line x1="22" y1="2" x2="11" y2="13" />
						<polygon points="22 2 15 22 11 13 2 9 22 2" />
					</svg>
				</button>
			</div>
		</div>
	);
}

import React, { useState, useCallback, useRef, useEffect } from 'react';
import type {
	PreviewMessage,
	ButtonChoice,
	ChatNode,
	ChatEdge,
	SendMessageConfig,
	SendImageConfig,
	AskQuestionConfig,
	AskButtonsConfig,
	AskQuickReplyConfig,
	IntentMatchConfig,
	ConditionConfig,
	AIReplyConfig,
	HandoffConfig,
	EndChatConfig,
	GoToFlowConfig,
	DelayConfig,
} from '../types';
import { useChatBuilderStore } from '../store/builder-store';

const styles = {
	container: {
		display: 'flex',
		flexDirection: 'column' as const,
		maxWidth: '360px',
		width: '100%',
		height: '100%',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		borderRadius: '16px',
		border: '1px solid var(--color-border)',
		overflow: 'hidden',
	},
	header: {
		display: 'flex',
		alignItems: 'center',
		gap: '10px',
		padding: '12px 16px',
		borderBottom: '1px solid var(--color-border)',
		fontWeight: 600,
		fontSize: '14px',
	},
	headerDot: {
		width: '8px',
		height: '8px',
		borderRadius: '50%',
		background: '#22c55e',
	},
	chatArea: {
		flex: 1,
		overflowY: 'auto' as const,
		padding: '16px',
		display: 'flex',
		flexDirection: 'column' as const,
		gap: '12px',
	},
	botRow: {
		display: 'flex',
		alignItems: 'flex-end',
		gap: '8px',
		maxWidth: '85%',
	},
	userRow: {
		display: 'flex',
		alignItems: 'flex-end',
		gap: '8px',
		maxWidth: '85%',
		alignSelf: 'flex-end' as const,
		flexDirection: 'row-reverse' as const,
	},
	avatar: {
		width: '28px',
		height: '28px',
		borderRadius: '50%',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		fontSize: '12px',
		fontWeight: 700,
		flexShrink: 0,
	},
	botAvatar: {
		background: '#3b82f620',
		color: '#3b82f6',
	},
	userAvatar: {
		background: '#64748b20',
		color: '#64748b',
	},
	botBubble: {
		background: '#3b82f615',
		border: '1px solid #3b82f630',
		borderRadius: '16px 16px 16px 4px',
		padding: '10px 14px',
		fontSize: '13px',
		lineHeight: 1.5,
	},
	userBubble: {
		background: '#64748b15',
		border: '1px solid #64748b30',
		borderRadius: '16px 16px 4px 16px',
		padding: '10px 14px',
		fontSize: '13px',
		lineHeight: 1.5,
	},
	systemBubble: {
		alignSelf: 'center' as const,
		background: '#f59e0b15',
		border: '1px solid #f59e0b30',
		borderRadius: '8px',
		padding: '6px 14px',
		fontSize: '12px',
		color: '#f59e0b',
		textAlign: 'center' as const,
		fontWeight: 500,
	},
	buttonsContainer: {
		display: 'flex',
		flexWrap: 'wrap' as const,
		gap: '6px',
		marginTop: '8px',
	},
	buttonPill: {
		padding: '6px 14px',
		borderRadius: '20px',
		border: '1px solid var(--duradx-primary, #8b5cf6)',
		background: 'transparent',
		color: 'var(--duradx-primary, #8b5cf6)',
		fontSize: '12px',
		fontWeight: 500,
		cursor: 'pointer',
		transition: 'background 0.15s',
	},
	buttonPillHover: {
		background: 'var(--duradx-primary, #8b5cf6)',
		color: '#fff',
	},
	chipContainer: {
		display: 'flex',
		flexWrap: 'wrap' as const,
		gap: '6px',
		marginTop: '8px',
	},
	chip: {
		padding: '4px 12px',
		borderRadius: '14px',
		border: '1px solid #14b8a6',
		background: '#14b8a610',
		color: '#14b8a6',
		fontSize: '12px',
		fontWeight: 500,
		cursor: 'pointer',
	},
	typingDots: {
		display: 'flex',
		gap: '4px',
		padding: '10px 14px',
		background: '#3b82f615',
		border: '1px solid #3b82f630',
		borderRadius: '16px 16px 16px 4px',
	},
	dot: {
		width: '6px',
		height: '6px',
		borderRadius: '50%',
		background: '#3b82f6',
		opacity: 0.5,
	},
	controls: {
		display: 'flex',
		gap: '8px',
		padding: '12px 16px',
		borderTop: '1px solid var(--color-border)',
	},
	controlBtn: {
		flex: 1,
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		gap: '6px',
		height: '34px',
		border: '1px solid var(--color-border)',
		borderRadius: '8px',
		background: 'transparent',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		fontSize: '12px',
		fontWeight: 500,
	},
	controlBtnPrimary: {
		background: 'var(--duradx-primary, #8b5cf6)',
		borderColor: 'var(--duradx-primary, #8b5cf6)',
		color: '#fff',
	},
	emptyState: {
		display: 'flex',
		flexDirection: 'column' as const,
		alignItems: 'center',
		justifyContent: 'center',
		flex: 1,
		opacity: 0.4,
		gap: '8px',
		fontSize: '13px',
		textAlign: 'center' as const,
		padding: '24px',
	},
	imageBubble: {
		maxWidth: '200px',
		borderRadius: '12px',
		overflow: 'hidden',
	},
	imageCaption: {
		fontSize: '11px',
		opacity: 0.7,
		marginTop: '4px',
	},
};

let msgCounter = 0;
function nextMsgId(): string {
	return `prev_${++msgCounter}`;
}

function TypingIndicator() {
	return (
		<div style={styles.botRow}>
			<div style={{ ...styles.avatar, ...styles.botAvatar }}>B</div>
			<div style={styles.typingDots}>
				<div style={{ ...styles.dot, animation: 'chatPreviewBounce 1.2s infinite 0s' }} />
				<div style={{ ...styles.dot, animation: 'chatPreviewBounce 1.2s infinite 0.2s' }} />
				<div style={{ ...styles.dot, animation: 'chatPreviewBounce 1.2s infinite 0.4s' }} />
			</div>
		</div>
	);
}

function ChoiceButton({ label, onClick }: { label: string; onClick: () => void }) {
	const [hovered, setHovered] = useState(false);
	return (
		<button
			style={{ ...styles.buttonPill, ...(hovered ? styles.buttonPillHover : {}) }}
			onClick={onClick}
			onMouseEnter={() => setHovered(true)}
			onMouseLeave={() => setHovered(false)}
		>
			{label}
		</button>
	);
}

export default function ChatPreview() {
	const { nodes, edges, selectNode } = useChatBuilderStore();
	const [messages, setMessages] = useState<PreviewMessage[]>([]);
	const [currentNodeId, setCurrentNodeId] = useState<string | null>(null);
	const [waitingForInput, setWaitingForInput] = useState(false);
	const [showTyping, setShowTyping] = useState(false);
	const chatEndRef = useRef<HTMLDivElement>(null);

	useEffect(() => {
		chatEndRef.current?.scrollIntoView({ behavior: 'smooth' });
	}, [messages, showTyping]);

	const findStartNode = useCallback((): string | null => {
		if (nodes.length === 0) return null;
		const targetIds = new Set(edges.map((e) => e.target));
		const roots = nodes.filter((n) => !targetIds.has(n.id));
		return roots.length > 0 ? roots[0].id : nodes[0].id;
	}, [nodes, edges]);

	const getOutgoingEdges = useCallback((nodeId: string, handle?: string): ChatEdge[] => {
		return edges.filter((e) => e.source === nodeId && (!handle || e.sourceHandle === handle));
	}, [edges]);

	const getNextNodeId = useCallback((nodeId: string, handle?: string): string | null => {
		const outgoing = getOutgoingEdges(nodeId, handle);
		return outgoing.length > 0 ? outgoing[0].target : null;
	}, [getOutgoingEdges]);

	const processNode = useCallback((nodeId: string) => {
		const node = nodes.find((n) => n.id === nodeId);
		if (!node) return;

		selectNode(nodeId);
		setCurrentNodeId(nodeId);

		const config = node.config as any;

		switch (node.type) {
			case 'sendMessage': {
				const c = config as SendMessageConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'text',
					content: c.text || '(empty message)', nodeId,
				}]);
				break;
			}
			case 'sendImage': {
				const c = config as SendImageConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'image',
					content: c.caption || c.url || '(image)', nodeId,
				}]);
				break;
			}
			case 'sendCarousel': {
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'carousel',
					content: '[Carousel]', cards: config.cards, nodeId,
				}]);
				break;
			}
			case 'askQuestion': {
				const c = config as AskQuestionConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'text',
					content: c.prompt || '(question)', nodeId,
				}]);
				setWaitingForInput(true);
				return;
			}
			case 'askButtons': {
				const c = config as AskButtonsConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'buttons',
					content: c.prompt || '(choose an option)',
					buttons: c.buttons, nodeId,
				}]);
				setWaitingForInput(true);
				return;
			}
			case 'askQuickReply': {
				const c = config as AskQuickReplyConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'quickReply',
					content: c.prompt || '(quick reply)',
					replies: c.replies, nodeId,
				}]);
				setWaitingForInput(true);
				return;
			}
			case 'intentMatch': {
				const c = config as IntentMatchConfig;
				const intentLabels = c.intents.map((i) => i.intent);
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'buttons',
					content: 'Choose an intent:',
					buttons: [
						...intentLabels.map((i) => ({ id: `intent_${i}`, label: i })),
						{ id: 'fallback', label: 'Fallback' },
					],
					nodeId,
				}]);
				setWaitingForInput(true);
				return;
			}
			case 'condition': {
				const c = config as ConditionConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'buttons',
					content: `Condition: ${c.expression || '(no expression)'}`,
					buttons: [
						{ id: 'true', label: 'True' },
						{ id: 'false', label: 'False' },
					],
					nodeId,
				}]);
				setWaitingForInput(true);
				return;
			}
			case 'setVariable': {
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'system',
					content: `Set ${config.variableName} = ${config.value}`, nodeId,
				}]);
				break;
			}
			case 'aiReply': {
				const c = config as AIReplyConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'text',
					content: `[AI Reply: ${c.model}]`, nodeId,
				}]);
				break;
			}
			case 'apiCall': {
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'system',
					content: `API Call: ${config.method} ${config.url || '(no url)'}`, nodeId,
				}]);
				break;
			}
			case 'handoff': {
				const c = config as HandoffConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'system',
					content: c.message || 'Transferring to human agent...', nodeId,
				}]);
				return;
			}
			case 'endChat': {
				const c = config as EndChatConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'system',
					content: c.message || 'Chat ended.', nodeId,
				}]);
				return;
			}
			case 'goToFlow': {
				const c = config as GoToFlowConfig;
				setMessages((prev) => [...prev, {
					id: nextMsgId(), sender: 'bot', type: 'system',
					content: `Go to flow: ${c.flowName || c.flowId || '(unknown)'}`, nodeId,
				}]);
				return;
			}
			case 'delay': {
				const c = config as DelayConfig;
				if (c.showTyping) {
					setShowTyping(true);
					setTimeout(() => {
						setShowTyping(false);
						const next = getNextNodeId(nodeId);
						if (next) processNode(next);
					}, Math.min(c.duration || 1000, 2000));
					return;
				}
				break;
			}
			default:
				break;
		}

		// Auto-advance for non-waiting nodes
		const next = getNextNodeId(nodeId);
		if (next) {
			setTimeout(() => processNode(next), 300);
		}
	}, [nodes, edges, selectNode, getNextNodeId, getOutgoingEdges]);

	const handleRestart = useCallback(() => {
		msgCounter = 0;
		setMessages([]);
		setCurrentNodeId(null);
		setWaitingForInput(false);
		setShowTyping(false);

		const startId = findStartNode();
		if (startId) {
			processNode(startId);
		}
	}, [findStartNode, processNode]);

	const handleStepForward = useCallback(() => {
		if (!currentNodeId) {
			const startId = findStartNode();
			if (startId) processNode(startId);
			return;
		}

		if (waitingForInput) return;

		const next = getNextNodeId(currentNodeId);
		if (next) processNode(next);
	}, [currentNodeId, waitingForInput, findStartNode, processNode, getNextNodeId]);

	const handleButtonClick = useCallback((button: ButtonChoice, nodeId: string) => {
		const node = nodes.find((n) => n.id === nodeId);
		if (!node) return;

		setMessages((prev) => [...prev, {
			id: nextMsgId(), sender: 'user', type: 'text',
			content: button.label, nodeId,
		}]);
		setWaitingForInput(false);

		let handle: string | undefined;
		if (node.type === 'askButtons') {
			handle = `btn_${button.id}`;
		} else if (node.type === 'intentMatch') {
			handle = button.id;
		} else if (node.type === 'condition') {
			handle = button.id;
		}

		const next = getNextNodeId(nodeId, handle);
		if (!next) {
			// Fallback: try any outgoing edge
			const fallback = getNextNodeId(nodeId);
			if (fallback) setTimeout(() => processNode(fallback), 300);
		} else {
			setTimeout(() => processNode(next), 300);
		}
	}, [nodes, getNextNodeId, processNode]);

	const handleQuickReply = useCallback((reply: string, nodeId: string) => {
		setMessages((prev) => [...prev, {
			id: nextMsgId(), sender: 'user', type: 'text',
			content: reply, nodeId,
		}]);
		setWaitingForInput(false);

		const next = getNextNodeId(nodeId);
		if (next) setTimeout(() => processNode(next), 300);
	}, [getNextNodeId, processNode]);

	const handleTextInput = useCallback((nodeId: string) => {
		setMessages((prev) => [...prev, {
			id: nextMsgId(), sender: 'user', type: 'text',
			content: '(user input)', nodeId,
		}]);
		setWaitingForInput(false);

		const next = getNextNodeId(nodeId);
		if (next) setTimeout(() => processNode(next), 300);
	}, [getNextNodeId, processNode]);

	const renderMessage = (msg: PreviewMessage) => {
		if (msg.type === 'system') {
			return (
				<div key={msg.id} style={styles.systemBubble}>{msg.content}</div>
			);
		}

		if (msg.type === 'typing') {
			return <TypingIndicator key={msg.id} />;
		}

		const isBot = msg.sender === 'bot';
		const rowStyle = isBot ? styles.botRow : styles.userRow;
		const avatarStyle = isBot
			? { ...styles.avatar, ...styles.botAvatar }
			: { ...styles.avatar, ...styles.userAvatar };
		const bubbleStyle = isBot ? styles.botBubble : styles.userBubble;

		return (
			<div key={msg.id} style={rowStyle}>
				<div style={avatarStyle}>{isBot ? 'B' : 'U'}</div>
				<div>
					<div style={bubbleStyle}>
						{msg.type === 'image' ? (
							<div style={styles.imageBubble}>
								<div style={{ fontSize: 11, opacity: 0.5 }}>[Image]</div>
								{msg.content && <div style={styles.imageCaption}>{msg.content}</div>}
							</div>
						) : msg.type === 'carousel' ? (
							<div>
								{(msg.cards || []).map((card, i) => (
									<div key={i} style={{ marginBottom: i < (msg.cards?.length ?? 0) - 1 ? 8 : 0, padding: '4px 0', borderBottom: i < (msg.cards?.length ?? 0) - 1 ? '1px solid var(--color-border)' : 'none' }}>
										<div style={{ fontWeight: 600, fontSize: 12 }}>{card.title}</div>
										{card.subtitle && <div style={{ fontSize: 11, opacity: 0.6 }}>{card.subtitle}</div>}
									</div>
								))}
							</div>
						) : (
							msg.content
						)}
					</div>

					{msg.type === 'buttons' && msg.buttons && waitingForInput && msg.nodeId === currentNodeId && (
						<div style={styles.buttonsContainer}>
							{msg.buttons.map((btn) => (
								<ChoiceButton
									key={btn.id}
									label={btn.label}
									onClick={() => handleButtonClick(btn, msg.nodeId)}
								/>
							))}
						</div>
					)}

					{msg.type === 'quickReply' && msg.replies && waitingForInput && msg.nodeId === currentNodeId && (
						<div style={styles.chipContainer}>
							{msg.replies.map((reply, i) => (
								<button
									key={i}
									style={styles.chip}
									onClick={() => handleQuickReply(reply, msg.nodeId)}
								>
									{reply}
								</button>
							))}
						</div>
					)}

					{msg.type === 'text' && msg.sender === 'bot' && waitingForInput && msg.nodeId === currentNodeId && (
						<div style={{ marginTop: 8 }}>
							<button
								style={{ ...styles.chip, borderColor: '#3b82f6', color: '#3b82f6', background: '#3b82f610' }}
								onClick={() => handleTextInput(msg.nodeId)}
							>
								Simulate input
							</button>
						</div>
					)}
				</div>
			</div>
		);
	};

	return (
		<div style={styles.container}>
			<style>{`@keyframes chatPreviewBounce { 0%, 80%, 100% { transform: translateY(0); opacity: 0.5; } 40% { transform: translateY(-4px); opacity: 1; } }`}</style>

			<div style={styles.header}>
				<div style={styles.headerDot} />
				Chat Preview
			</div>

			<div style={styles.chatArea}>
				{messages.length === 0 && !showTyping && (
					<div style={styles.emptyState}>
						<svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
							<path d="M21 15a2 2 0 01-2 2H7l-4 4V5a2 2 0 012-2h14a2 2 0 012 2z" />
						</svg>
						<div>Click Restart to begin the conversation preview</div>
					</div>
				)}

				{messages.map(renderMessage)}

				{showTyping && <TypingIndicator />}

				<div ref={chatEndRef} />
			</div>

			<div style={styles.controls}>
				<button style={styles.controlBtn} onClick={handleRestart}>
					<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d="M1 4v6h6M23 20v-6h-6" />
						<path d="M20.49 9A9 9 0 005.64 5.64L1 10m22 4l-4.64 4.36A9 9 0 013.51 15" />
					</svg>
					Restart
				</button>
				<button
					style={{ ...styles.controlBtn, ...styles.controlBtnPrimary }}
					onClick={handleStepForward}
					disabled={waitingForInput}
				>
					<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d="M5 3l14 9-14 9V3z" />
					</svg>
					Step Forward
				</button>
			</div>
		</div>
	);
}

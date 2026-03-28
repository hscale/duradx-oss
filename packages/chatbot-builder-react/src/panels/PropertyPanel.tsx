import React from 'react';
import { useChatBuilderStore } from '../store/builder-store';
import { useValidationStore } from '../store/validation-store';
import { NODE_REGISTRY } from '../constants';

import SendMessageEditor from '../editors/SendMessageEditor';
import SendImageEditor from '../editors/SendImageEditor';
import SendCarouselEditor from '../editors/SendCarouselEditor';
import AskQuestionEditor from '../editors/AskQuestionEditor';
import AskButtonsEditor from '../editors/AskButtonsEditor';
import AskQuickReplyEditor from '../editors/AskQuickReplyEditor';
import IntentMatchEditor from '../editors/IntentMatchEditor';
import ConditionEditor from '../editors/ConditionEditor';
import SetVariableEditor from '../editors/SetVariableEditor';
import AIReplyEditor from '../editors/AIReplyEditor';
import ApiCallEditor from '../editors/ApiCallEditor';
import HandoffEditor from '../editors/HandoffEditor';
import EndChatEditor from '../editors/EndChatEditor';
import GoToFlowEditor from '../editors/GoToFlowEditor';
import DelayEditor from '../editors/DelayEditor';
import GenericEditor from '../editors/GenericEditor';

const styles = {
	container: {
		display: 'flex',
		flexDirection: 'column' as const,
		height: '100%',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		borderLeft: '1px solid var(--color-border)',
		overflow: 'hidden',
	},
	header: {
		display: 'flex',
		alignItems: 'center',
		gap: '10px',
		padding: '12px 16px',
		borderBottom: '1px solid var(--color-border)',
	},
	headerIcon: {
		width: '32px',
		height: '32px',
		borderRadius: '8px',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		flexShrink: 0,
	},
	headerText: {
		flex: 1,
		minWidth: 0,
	},
	headerLabel: {
		fontSize: '14px',
		fontWeight: 600,
	},
	headerId: {
		fontSize: '11px',
		fontFamily: 'var(--duradx-font-code)',
		opacity: 0.4,
	},
	actions: {
		display: 'flex',
		gap: '4px',
	},
	actionBtn: {
		width: '28px',
		height: '28px',
		border: '1px solid var(--color-border)',
		borderRadius: '6px',
		background: 'transparent',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		opacity: 0.7,
	},
	body: {
		flex: 1,
		overflowY: 'auto' as const,
		padding: '16px',
	},
	field: {
		marginBottom: '14px',
	},
	label: {
		display: 'block',
		fontSize: '12px',
		fontWeight: 500,
		marginBottom: '4px',
		opacity: 0.7,
	},
	input: {
		width: '100%',
		padding: '7px 10px',
		border: '1px solid var(--color-border)',
		borderRadius: '6px',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		fontSize: '13px',
		fontFamily: 'inherit',
		boxSizing: 'border-box' as const,
		outline: 'none',
	},
	textarea: {
		width: '100%',
		padding: '7px 10px',
		border: '1px solid var(--color-border)',
		borderRadius: '6px',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		fontSize: '13px',
		fontFamily: 'inherit',
		boxSizing: 'border-box' as const,
		outline: 'none',
		resize: 'vertical' as const,
		minHeight: '60px',
	},
	issuesList: {
		marginBottom: '14px',
	},
	issueItem: {
		display: 'flex',
		alignItems: 'flex-start',
		gap: '6px',
		padding: '6px 8px',
		borderRadius: '6px',
		fontSize: '12px',
		marginBottom: '4px',
	},
	errorIssue: {
		background: 'rgba(239,68,68,0.1)',
		color: '#ef4444',
	},
	warningIssue: {
		background: 'rgba(245,158,11,0.1)',
		color: '#f59e0b',
	},
	divider: {
		height: '1px',
		background: 'var(--color-border)',
		margin: '14px 0',
	},
	editorLabel: {
		fontSize: '12px',
		fontWeight: 600,
		opacity: 0.5,
		textTransform: 'uppercase' as const,
		letterSpacing: '0.05em',
		marginBottom: '10px',
	},
	empty: {
		display: 'flex',
		flexDirection: 'column' as const,
		alignItems: 'center',
		justifyContent: 'center',
		height: '100%',
		opacity: 0.3,
		gap: '12px',
		padding: '24px',
		textAlign: 'center' as const,
	},
	emptyText: {
		fontSize: '13px',
	},
};

function getEditorForType(
	type: string,
	config: any,
	onUpdate: (config: any) => void
): React.ReactNode {
	const props = { config, onChange: onUpdate };
	switch (type) {
		case 'sendMessage': return <SendMessageEditor {...props} />;
		case 'sendImage': return <SendImageEditor {...props} />;
		case 'sendCarousel': return <SendCarouselEditor {...props} />;
		case 'askQuestion': return <AskQuestionEditor {...props} />;
		case 'askButtons': return <AskButtonsEditor {...props} />;
		case 'askQuickReply': return <AskQuickReplyEditor {...props} />;
		case 'intentMatch': return <IntentMatchEditor {...props} />;
		case 'condition': return <ConditionEditor {...props} />;
		case 'setVariable': return <SetVariableEditor {...props} />;
		case 'aiReply': return <AIReplyEditor {...props} />;
		case 'apiCall': return <ApiCallEditor {...props} />;
		case 'handoff': return <HandoffEditor {...props} />;
		case 'endChat': return <EndChatEditor {...props} />;
		case 'goToFlow': return <GoToFlowEditor {...props} />;
		case 'delay': return <DelayEditor {...props} />;
		default: return <GenericEditor {...props} />;
	}
}

export default function PropertyPanel() {
	const { selectedNodeId, nodes, updateNode, duplicateNode, deleteNode } = useChatBuilderStore();
	const { getIssuesForNode } = useValidationStore();

	const node = selectedNodeId ? nodes.find((n) => n.id === selectedNodeId) : null;

	if (!node) {
		return (
			<div style={styles.container}>
				<div style={styles.empty}>
					<svg width="40" height="40" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
						<path d="M15 15l-2 5L9 9l11 4-5 2zm0 0l5 5" />
					</svg>
					<div style={styles.emptyText}>Select a node to view its properties</div>
				</div>
			</div>
		);
	}

	const info = NODE_REGISTRY[node.type];
	const issues = getIssuesForNode(node.id);

	const handleConfigUpdate = (newConfig: any) => {
		updateNode(node.id, { config: newConfig });
	};

	return (
		<div style={styles.container}>
			<div style={styles.header}>
				<div style={{ ...styles.headerIcon, background: info.colorHex + '20' }}>
					<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke={info.colorHex} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d={info.icon} />
					</svg>
				</div>
				<div style={styles.headerText}>
					<div style={styles.headerLabel}>{info.label}</div>
					<div style={styles.headerId}>{node.id}</div>
				</div>
				<div style={styles.actions}>
					<button
						style={styles.actionBtn}
						title="Duplicate"
						onClick={() => duplicateNode(node.id)}
					>
						<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
							<rect x="9" y="9" width="13" height="13" rx="2" />
							<path d="M5 15H4a2 2 0 01-2-2V4a2 2 0 012-2h9a2 2 0 012 2v1" />
						</svg>
					</button>
					<button
						style={{ ...styles.actionBtn, color: '#ef4444' }}
						title="Delete"
						onClick={() => deleteNode(node.id)}
					>
						<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
							<path d="M3 6h18M19 6v14a2 2 0 01-2 2H7a2 2 0 01-2-2V6m3 0V4a2 2 0 012-2h4a2 2 0 012 2v2" />
						</svg>
					</button>
				</div>
			</div>

			<div style={styles.body}>
				{issues.length > 0 && (
					<div style={styles.issuesList}>
						{issues.map((issue) => (
							<div
								key={issue.id}
								style={{
									...styles.issueItem,
									...(issue.severity === 'error' ? styles.errorIssue : styles.warningIssue),
								}}
							>
								<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" style={{ flexShrink: 0, marginTop: '1px' }}>
									{issue.severity === 'error'
										? <circle cx="12" cy="12" r="10" />
										: <path d="M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0z" />
									}
								</svg>
								<span>{issue.message}</span>
							</div>
						))}
					</div>
				)}

				<div style={styles.field}>
					<label style={styles.label}>Label</label>
					<input
						style={styles.input}
						value={node.label}
						onChange={(e) => updateNode(node.id, { label: e.target.value })}
					/>
				</div>

				<div style={styles.field}>
					<label style={styles.label}>Description</label>
					<textarea
						style={styles.textarea}
						value={node.description || ''}
						onChange={(e) => updateNode(node.id, { description: e.target.value })}
						placeholder="Optional description..."
					/>
				</div>

				<div style={styles.divider} />
				<div style={styles.editorLabel}>Configuration</div>

				{getEditorForType(node.type, node.config as any, handleConfigUpdate)}
			</div>
		</div>
	);
}

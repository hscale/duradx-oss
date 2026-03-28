import React, { useState } from 'react';
import type { ToolCallInfo } from '../ai/types';

const STATUS_COLORS: Record<ToolCallInfo['status'], string> = {
	done: '#22c55e',
	error: '#ef4444',
	running: '#f59e0b',
	pending: '#94a3b8',
};

const STATUS_LABELS: Record<ToolCallInfo['status'], string> = {
	done: 'Completed',
	error: 'Failed',
	running: 'Running',
	pending: 'Pending',
};

const TOOL_ICONS: Record<string, string> = {
	add_node: 'M12 4v16m8-8H4',
	remove_node: 'M6 18L18 6M6 6l12 12',
	connect_nodes: 'M13 17l5-5-5-5M6 17l5-5-5-5',
	update_node: 'M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z',
	validate_workflow: 'M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z',
};

const styles = {
	card: {
		border: '1px solid var(--color-border)',
		borderRadius: '8px',
		margin: '6px 0',
		overflow: 'hidden',
		fontSize: '12px',
	},
	header: {
		display: 'flex',
		alignItems: 'center',
		gap: '8px',
		padding: '8px 10px',
		cursor: 'pointer',
		userSelect: 'none' as const,
	},
	dot: {
		width: '8px',
		height: '8px',
		borderRadius: '50%',
		flexShrink: 0,
	},
	icon: {
		flexShrink: 0,
		opacity: 0.6,
	},
	label: {
		fontWeight: 600,
		fontFamily: 'var(--duradx-font-code)',
	},
	summary: {
		flex: 1,
		opacity: 0.6,
		overflow: 'hidden',
		textOverflow: 'ellipsis',
		whiteSpace: 'nowrap' as const,
	},
	chevron: {
		flexShrink: 0,
		opacity: 0.4,
		transition: 'transform 0.15s',
	},
	detail: {
		borderTop: '1px solid var(--color-border)',
		padding: '8px 10px',
	},
	detailLabel: {
		fontSize: '10px',
		fontWeight: 600,
		textTransform: 'uppercase' as const,
		opacity: 0.4,
		marginBottom: '4px',
	},
	pre: {
		fontFamily: 'var(--duradx-font-code)',
		fontSize: '11px',
		lineHeight: 1.5,
		background: 'rgba(0,0,0,0.15)',
		borderRadius: '4px',
		padding: '6px 8px',
		margin: '0 0 8px',
		overflowX: 'auto' as const,
		whiteSpace: 'pre-wrap' as const,
		wordBreak: 'break-word' as const,
	},
};

function getSummary(tc: ToolCallInfo): string {
	const keys = Object.keys(tc.input);
	if (keys.length === 0) return '';
	const first = tc.input[keys[0]];
	return typeof first === 'string' ? first : JSON.stringify(first).slice(0, 60);
}

export default function ToolCallCard({ toolCall }: { toolCall: ToolCallInfo }) {
	const [expanded, setExpanded] = useState(false);

	const color = STATUS_COLORS[toolCall.status];
	const iconPath = TOOL_ICONS[toolCall.name] || 'M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.066 2.573c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.573 1.066c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.066-2.573c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z';

	return (
		<div style={styles.card}>
			<div style={styles.header} onClick={() => setExpanded(!expanded)}>
				<div style={{ ...styles.dot, background: color }} />
				<svg style={styles.icon} width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
					<path d={iconPath} />
				</svg>
				<span style={styles.label}>{toolCall.name}</span>
				<span style={styles.summary}>{getSummary(toolCall)}</span>
				<svg
					style={{ ...styles.chevron, transform: expanded ? 'rotate(180deg)' : 'rotate(0deg)' }}
					width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2"
				>
					<path d="M6 9l6 6 6-6" />
				</svg>
			</div>
			{expanded && (
				<div style={styles.detail}>
					<div style={styles.detailLabel}>Input</div>
					<pre style={styles.pre}>{JSON.stringify(toolCall.input, null, 2)}</pre>
					{toolCall.result && (
						<>
							<div style={styles.detailLabel}>Result ({STATUS_LABELS[toolCall.status]})</div>
							<pre style={{ ...styles.pre, borderLeft: `3px solid ${color}` }}>
								{toolCall.result}
							</pre>
						</>
					)}
				</div>
			)}
		</div>
	);
}

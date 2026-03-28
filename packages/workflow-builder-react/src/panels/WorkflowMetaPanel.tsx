import React from 'react';
import { useBuilderStore } from '../store/builder-store';
import { useValidationStore } from '../store/validation-store';

const styles = {
	container: {
		display: 'flex',
		flexDirection: 'column' as const,
		height: '100%',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		overflow: 'hidden',
	},
	header: {
		padding: '14px 16px',
		borderBottom: '1px solid var(--color-border)',
		fontSize: '14px',
		fontWeight: 600,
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
	inputDisabled: {
		opacity: 0.5,
		cursor: 'not-allowed',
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
	row: {
		display: 'flex',
		gap: '10px',
	},
	section: {
		fontSize: '12px',
		fontWeight: 600,
		textTransform: 'uppercase' as const,
		letterSpacing: '0.05em',
		opacity: 0.5,
		margin: '18px 0 10px',
	},
	divider: {
		height: '1px',
		background: 'var(--color-border)',
		margin: '16px 0',
	},
	statsRow: {
		display: 'flex',
		gap: '12px',
		flexWrap: 'wrap' as const,
	},
	stat: {
		flex: 1,
		minWidth: '80px',
		padding: '10px 12px',
		borderRadius: '8px',
		border: '1px solid var(--color-border)',
		textAlign: 'center' as const,
	},
	statValue: {
		fontSize: '20px',
		fontWeight: 700,
		fontFamily: 'var(--duradx-font-code)',
	},
	statLabel: {
		fontSize: '11px',
		opacity: 0.5,
		marginTop: '2px',
	},
};

export default function WorkflowMetaPanel() {
	const { workflow, updateWorkflowMeta, nodes, edges } = useBuilderStore();
	const { errors } = useValidationStore();

	return (
		<div style={styles.container}>
			<div style={styles.header}>Workflow Settings</div>
			<div style={styles.body}>
				<div style={styles.field}>
					<label style={styles.label}>Name</label>
					<input
						style={styles.input}
						value={workflow.name}
						onChange={(e) => updateWorkflowMeta({ name: e.target.value })}
					/>
				</div>

				<div style={styles.field}>
					<label style={styles.label}>Description</label>
					<textarea
						style={styles.textarea}
						value={workflow.description}
						onChange={(e) => updateWorkflowMeta({ description: e.target.value })}
						placeholder="What does this workflow do?"
					/>
				</div>

				<div style={styles.row}>
					<div style={{ ...styles.field, flex: 1 }}>
						<label style={styles.label}>Queue Name</label>
						<input
							style={styles.input}
							value={workflow.queueName}
							onChange={(e) => updateWorkflowMeta({ queueName: e.target.value })}
						/>
					</div>
					<div style={{ ...styles.field, flex: 1 }}>
						<label style={styles.label}>Priority</label>
						<input
							style={styles.input}
							type="number"
							value={workflow.priority}
							onChange={(e) => updateWorkflowMeta({ priority: Number(e.target.value) })}
						/>
					</div>
				</div>

				<div style={styles.row}>
					<div style={{ ...styles.field, flex: 1 }}>
						<label style={styles.label}>Timeout (sec)</label>
						<input
							style={styles.input}
							type="number"
							value={workflow.timeout}
							onChange={(e) => updateWorkflowMeta({ timeout: Number(e.target.value) })}
						/>
					</div>
					<div style={{ ...styles.field, flex: 1 }}>
						<label style={styles.label}>Version</label>
						<input
							style={{ ...styles.input, ...styles.inputDisabled }}
							value={workflow.version}
							disabled
						/>
					</div>
				</div>

				<div style={styles.section}>Retry Policy</div>

				<div style={styles.row}>
					<div style={{ ...styles.field, flex: 1 }}>
						<label style={styles.label}>Max Attempts</label>
						<input
							style={styles.input}
							type="number"
							value={workflow.retryPolicy.maxAttempts}
							onChange={(e) =>
								updateWorkflowMeta({
									retryPolicy: { ...workflow.retryPolicy, maxAttempts: Number(e.target.value) },
								})
							}
						/>
					</div>
					<div style={{ ...styles.field, flex: 1 }}>
						<label style={styles.label}>Initial Interval</label>
						<input
							style={styles.input}
							value={workflow.retryPolicy.initialInterval}
							onChange={(e) =>
								updateWorkflowMeta({
									retryPolicy: { ...workflow.retryPolicy, initialInterval: e.target.value },
								})
							}
						/>
					</div>
				</div>

				<div style={styles.field}>
					<label style={styles.label}>Backoff Coefficient</label>
					<input
						style={styles.input}
						type="number"
						step="0.1"
						value={workflow.retryPolicy.backoffCoefficient}
						onChange={(e) =>
							updateWorkflowMeta({
								retryPolicy: { ...workflow.retryPolicy, backoffCoefficient: Number(e.target.value) },
							})
						}
					/>
				</div>

				<div style={styles.divider} />
				<div style={styles.section}>Stats</div>

				<div style={styles.statsRow}>
					<div style={styles.stat}>
						<div style={styles.statValue}>{nodes.length}</div>
						<div style={styles.statLabel}>Nodes</div>
					</div>
					<div style={styles.stat}>
						<div style={styles.statValue}>{edges.length}</div>
						<div style={styles.statLabel}>Edges</div>
					</div>
					<div style={styles.stat}>
						<div style={{ ...styles.statValue, color: errors.length > 0 ? '#ef4444' : undefined }}>
							{errors.length}
						</div>
						<div style={styles.statLabel}>Errors</div>
					</div>
				</div>
			</div>
		</div>
	);
}

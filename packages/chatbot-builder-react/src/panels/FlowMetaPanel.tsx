import React, { useState } from 'react';
import { useChatBuilderStore } from '../store/builder-store';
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
	row: {
		display: 'flex',
		gap: '10px',
	},
	varRow: {
		display: 'flex',
		alignItems: 'center',
		gap: '8px',
		marginBottom: '8px',
	},
	varInput: {
		flex: 1,
		padding: '6px 8px',
		border: '1px solid var(--color-border)',
		borderRadius: '6px',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		fontSize: '12px',
		fontFamily: 'var(--duradx-font-code)',
		boxSizing: 'border-box' as const,
		outline: 'none',
	},
	removeBtn: {
		width: '24px',
		height: '24px',
		border: '1px solid var(--color-border)',
		borderRadius: '4px',
		background: 'transparent',
		color: '#ef4444',
		cursor: 'pointer',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		flexShrink: 0,
	},
	addBtn: {
		display: 'flex',
		alignItems: 'center',
		gap: '6px',
		padding: '6px 12px',
		border: '1px dashed var(--color-border)',
		borderRadius: '6px',
		background: 'transparent',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		fontSize: '12px',
		fontWeight: 500,
		opacity: 0.6,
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

export default function FlowMetaPanel() {
	const { flow, updateFlowMeta, nodes, edges } = useChatBuilderStore();
	const { errors } = useValidationStore();
	const [newKey, setNewKey] = useState('');
	const [newValue, setNewValue] = useState('');

	const variables = flow.variables ?? {};

	const handleAddVariable = () => {
		const key = newKey.trim();
		if (!key) return;
		updateFlowMeta({ variables: { ...variables, [key]: newValue } });
		setNewKey('');
		setNewValue('');
	};

	const handleRemoveVariable = (key: string) => {
		const updated = { ...variables };
		delete updated[key];
		updateFlowMeta({ variables: updated });
	};

	const handleUpdateVariable = (oldKey: string, value: string) => {
		updateFlowMeta({ variables: { ...variables, [oldKey]: value } });
	};

	return (
		<div style={styles.container}>
			<div style={styles.header}>Flow Settings</div>
			<div style={styles.body}>
				<div style={styles.field}>
					<label style={styles.label}>Name</label>
					<input
						style={styles.input}
						value={flow.name}
						onChange={(e) => updateFlowMeta({ name: e.target.value })}
					/>
				</div>

				<div style={styles.field}>
					<label style={styles.label}>Description</label>
					<textarea
						style={styles.textarea}
						value={flow.description}
						onChange={(e) => updateFlowMeta({ description: e.target.value })}
						placeholder="What does this chatbot flow do?"
					/>
				</div>

				<div style={styles.field}>
					<label style={styles.label}>Version</label>
					<input
						style={{ ...styles.input, ...styles.inputDisabled }}
						value={flow.version}
						disabled
					/>
				</div>

				<div style={styles.divider} />
				<div style={styles.section}>Variables</div>

				{Object.entries(variables).map(([key, value]) => (
					<div key={key} style={styles.varRow}>
						<input
							style={styles.varInput}
							value={key}
							disabled
							title={key}
						/>
						<input
							style={styles.varInput}
							value={value}
							onChange={(e) => handleUpdateVariable(key, e.target.value)}
							placeholder="Value"
						/>
						<button
							style={styles.removeBtn}
							onClick={() => handleRemoveVariable(key)}
							title="Remove variable"
						>
							<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
								<path d="M18 6L6 18M6 6l12 12" />
							</svg>
						</button>
					</div>
				))}

				<div style={styles.varRow}>
					<input
						style={styles.varInput}
						value={newKey}
						onChange={(e) => setNewKey(e.target.value)}
						placeholder="Key"
						onKeyDown={(e) => e.key === 'Enter' && handleAddVariable()}
					/>
					<input
						style={styles.varInput}
						value={newValue}
						onChange={(e) => setNewValue(e.target.value)}
						placeholder="Value"
						onKeyDown={(e) => e.key === 'Enter' && handleAddVariable()}
					/>
					<button
						style={{ ...styles.removeBtn, color: 'var(--duradx-primary, #8b5cf6)', borderColor: 'var(--duradx-primary, #8b5cf6)' }}
						onClick={handleAddVariable}
						title="Add variable"
					>
						<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
							<path d="M12 5v14M5 12h14" />
						</svg>
					</button>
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

import React from 'react';
import type { ChildWorkflowConfig } from '../types';

interface Props {
	config: ChildWorkflowConfig;
	onChange: (config: ChildWorkflowConfig) => void;
}

const inputStyle: React.CSSProperties = {
	width: '100%', padding: '7px 10px', borderRadius: 8,
	border: '1px solid var(--color-border)', background: 'var(--color-bg-primary)',
	color: 'var(--color-text-primary)', fontSize: 13, outline: 'none', fontFamily: 'inherit'
};

const labelStyle: React.CSSProperties = {
	display: 'block', fontSize: 12, fontWeight: 500,
	color: 'var(--color-text-secondary)', marginBottom: 4
};

const fieldStyle: React.CSSProperties = { marginBottom: 12 };

export default function ChildWorkflowEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Workflow Name</label>
				<input
					style={inputStyle}
					value={config.workflowName}
					onChange={e => onChange({ ...config, workflowName: e.target.value })}
					placeholder="e.g. payment-processing"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Input</label>
				<textarea
					style={{ ...inputStyle, minHeight: 80, resize: 'vertical' }}
					value={config.input ?? ''}
					onChange={e => onChange({ ...config, input: e.target.value || undefined })}
					placeholder='{"orderId": "abc-123"}'
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Task Queue</label>
				<input
					style={inputStyle}
					value={config.taskQueue ?? ''}
					onChange={e => onChange({ ...config, taskQueue: e.target.value || undefined })}
					placeholder="default"
				/>
			</div>
		</div>
	);
}

import React from 'react';
import type { ActivityConfig } from '../types';

interface Props {
	config: ActivityConfig;
	onChange: (config: ActivityConfig) => void;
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

export default function ActivityEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Function Name</label>
				<input
					style={inputStyle}
					value={config.functionName}
					onChange={e => onChange({ ...config, functionName: e.target.value })}
					placeholder="e.g. processOrder"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Task Queue</label>
				<input
					style={inputStyle}
					value={config.taskQueue}
					onChange={e => onChange({ ...config, taskQueue: e.target.value })}
					placeholder="e.g. default"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Timeout (seconds)</label>
				<input
					style={inputStyle}
					type="number"
					value={config.timeout ?? ''}
					onChange={e => onChange({ ...config, timeout: e.target.value ? Number(e.target.value) : undefined })}
					placeholder="30"
				/>
			</div>
		</div>
	);
}

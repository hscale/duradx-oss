import React from 'react';
import type { ConditionConfig } from '../types';

interface Props {
	config: ConditionConfig;
	onChange: (config: ConditionConfig) => void;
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

const infoBoxStyle: React.CSSProperties = {
	padding: '10px 12px', borderRadius: 8,
	background: 'var(--color-bg-secondary, #f5f5f5)',
	border: '1px solid var(--color-border)',
	fontSize: 12, lineHeight: 1.6
};

const dotStyle = (color: string): React.CSSProperties => ({
	display: 'inline-block', width: 8, height: 8, borderRadius: '50%',
	background: color, marginRight: 6, verticalAlign: 'middle'
});

export default function ConditionEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Expression</label>
				<textarea
					style={{ ...inputStyle, minHeight: 80, resize: 'vertical' }}
					value={config.expression}
					onChange={e => onChange({ ...config, expression: e.target.value })}
					placeholder="e.g. input.amount > 100"
				/>
			</div>
			<div style={infoBoxStyle}>
				<div style={{ marginBottom: 4 }}>
					<span style={dotStyle('#22c55e')} />
					True branch — left handle
				</div>
				<div>
					<span style={dotStyle('#ef4444')} />
					False branch — right handle
				</div>
			</div>
		</div>
	);
}

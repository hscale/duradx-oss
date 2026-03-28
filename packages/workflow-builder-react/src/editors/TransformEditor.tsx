import React from 'react';
import type { TransformConfig } from '../types';

interface Props {
	config: TransformConfig;
	onChange: (config: TransformConfig) => void;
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

export default function TransformEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Expression</label>
				<textarea
					style={{ ...inputStyle, minHeight: 80, resize: 'vertical' }}
					value={config.expression}
					onChange={e => onChange({ ...config, expression: e.target.value })}
					placeholder="e.g. { total: input.price * input.quantity }"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Output Variable</label>
				<input
					style={inputStyle}
					value={config.outputVariable ?? ''}
					onChange={e => onChange({ ...config, outputVariable: e.target.value || undefined })}
					placeholder="e.g. transformedData"
				/>
			</div>
		</div>
	);
}

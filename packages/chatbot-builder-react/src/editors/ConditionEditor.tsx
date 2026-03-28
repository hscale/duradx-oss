import React from 'react';
import type { ConditionConfig } from '../types';

interface Props {
	config: ConditionConfig;
	onChange: (config: ConditionConfig) => void;
}

const inputStyle: React.CSSProperties = {
	width: '100%',
	padding: '7px 10px',
	borderRadius: 8,
	border: '1px solid var(--color-border)',
	background: 'var(--color-bg-primary)',
	color: 'var(--color-text-primary)',
	fontSize: 13,
	outline: 'none',
};

const dot = (color: string): React.CSSProperties => ({
	width: 10,
	height: 10,
	borderRadius: '50%',
	background: color,
	display: 'inline-block',
});

const ConditionEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Expression
			<textarea
				rows={3}
				style={{ ...inputStyle, marginTop: 4, resize: 'vertical', fontFamily: 'monospace' }}
				value={config.expression}
				onChange={(e) => onChange({ ...config, expression: e.target.value })}
				placeholder="{{user_age}} >= 18"
			/>
		</label>

		<div
			style={{
				padding: '8px 10px',
				borderRadius: 8,
				background: 'rgba(124,58,237,0.08)',
				border: '1px solid rgba(124,58,237,0.2)',
				fontSize: 11,
				color: 'var(--color-text-secondary, #64748b)',
				lineHeight: 1.8,
			}}
		>
			<div><span style={dot('#22c55e')} /> <strong>True</strong> handle</div>
			<div><span style={dot('#ef4444')} /> <strong>False</strong> handle</div>
		</div>
	</div>
);

export default React.memo(ConditionEditor);

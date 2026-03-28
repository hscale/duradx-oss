import React from 'react';
import type { WaitConfig } from '../types';

interface Props {
	config: WaitConfig;
	onChange: (config: WaitConfig) => void;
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

const hintStyle: React.CSSProperties = {
	fontSize: 11, color: 'var(--color-text-tertiary, #999)', marginTop: 4
};

export default function WaitEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Duration (ISO 8601)</label>
				<input
					style={inputStyle}
					value={config.duration}
					onChange={e => onChange({ ...config, duration: e.target.value })}
					placeholder="PT5S"
				/>
				<div style={hintStyle}>
					PT5S = 5 seconds, PT1M = 1 minute, PT1H = 1 hour, P1D = 1 day
				</div>
			</div>
		</div>
	);
}

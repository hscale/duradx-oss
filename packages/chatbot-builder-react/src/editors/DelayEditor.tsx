import React from 'react';
import type { DelayConfig } from '../types';

interface Props {
	config: DelayConfig;
	onChange: (config: DelayConfig) => void;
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

const DelayEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Duration (ms)
			<input
				type="number"
				min={0}
				step={100}
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.duration}
				onChange={(e) => onChange({ ...config, duration: Number(e.target.value) })}
				placeholder="1000"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600, display: 'flex', alignItems: 'center', gap: 8 }}>
			<input
				type="checkbox"
				checked={config.showTyping ?? false}
				onChange={(e) => onChange({ ...config, showTyping: e.target.checked })}
			/>
			Show typing indicator
		</label>
	</div>
);

export default React.memo(DelayEditor);

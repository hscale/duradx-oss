import React from 'react';
import type { SendMessageConfig } from '../types';

interface Props {
	config: SendMessageConfig;
	onChange: (config: SendMessageConfig) => void;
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

const SendMessageEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Message Text
			<textarea
				rows={4}
				style={{ ...inputStyle, marginTop: 4, resize: 'vertical' }}
				value={config.text}
				onChange={(e) => onChange({ ...config, text: e.target.value })}
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600, display: 'flex', alignItems: 'center', gap: 8 }}>
			<input
				type="checkbox"
				checked={config.typing ?? false}
				onChange={(e) => onChange({ ...config, typing: e.target.checked })}
			/>
			Show typing indicator
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Typing Delay (ms)
			<input
				type="number"
				min={0}
				step={100}
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.typingDelay ?? 0}
				onChange={(e) => onChange({ ...config, typingDelay: Number(e.target.value) })}
			/>
		</label>
	</div>
);

export default React.memo(SendMessageEditor);

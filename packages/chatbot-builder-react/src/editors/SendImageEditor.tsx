import React from 'react';
import type { SendImageConfig } from '../types';

interface Props {
	config: SendImageConfig;
	onChange: (config: SendImageConfig) => void;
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

const SendImageEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Image URL
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.url}
				onChange={(e) => onChange({ ...config, url: e.target.value })}
				placeholder="https://example.com/image.png"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Caption
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.caption ?? ''}
				onChange={(e) => onChange({ ...config, caption: e.target.value })}
				placeholder="Optional caption"
			/>
		</label>
	</div>
);

export default React.memo(SendImageEditor);

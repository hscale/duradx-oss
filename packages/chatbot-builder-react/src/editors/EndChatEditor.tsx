import React from 'react';
import type { EndChatConfig } from '../types';

interface Props {
	config: EndChatConfig;
	onChange: (config: EndChatConfig) => void;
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

const EndChatEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Goodbye Message
			<textarea
				rows={3}
				style={{ ...inputStyle, marginTop: 4, resize: 'vertical' }}
				value={config.message ?? ''}
				onChange={(e) => onChange({ ...config, message: e.target.value })}
				placeholder="Thank you for chatting with us!"
			/>
		</label>
	</div>
);

export default React.memo(EndChatEditor);

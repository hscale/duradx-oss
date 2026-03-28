import React from 'react';
import type { AskQuickReplyConfig } from '../types';

interface Props {
	config: AskQuickReplyConfig;
	onChange: (config: AskQuickReplyConfig) => void;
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

const AskQuickReplyEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Prompt
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.prompt}
				onChange={(e) => onChange({ ...config, prompt: e.target.value })}
				placeholder="Choose a reply:"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Replies (comma-separated)
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={(config.replies ?? []).join(', ')}
				onChange={(e) =>
					onChange({
						...config,
						replies: e.target.value.split(',').map((s) => s.trim()).filter(Boolean),
					})
				}
				placeholder="Yes, No, Maybe"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Variable Name
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.variableName}
				onChange={(e) => onChange({ ...config, variableName: e.target.value })}
				placeholder="selected_reply"
			/>
		</label>
	</div>
);

export default React.memo(AskQuickReplyEditor);

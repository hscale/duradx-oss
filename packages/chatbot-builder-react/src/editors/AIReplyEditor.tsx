import React from 'react';
import type { AIReplyConfig } from '../types';

interface Props {
	config: AIReplyConfig;
	onChange: (config: AIReplyConfig) => void;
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

const AIReplyEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Model
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.model || 'azure/gpt-4o'}
				onChange={(e) => onChange({ ...config, model: e.target.value })}
				placeholder="azure/gpt-4o"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			System Prompt
			<textarea
				rows={4}
				style={{ ...inputStyle, marginTop: 4, resize: 'vertical' }}
				value={config.systemPrompt}
				onChange={(e) => onChange({ ...config, systemPrompt: e.target.value })}
				placeholder="You are a helpful assistant..."
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Max Tokens
			<input
				type="number"
				min={1}
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.maxTokens ?? ''}
				onChange={(e) =>
					onChange({ ...config, maxTokens: e.target.value ? Number(e.target.value) : undefined })
				}
				placeholder="1024"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Temperature
			<input
				type="number"
				min={0}
				max={2}
				step={0.1}
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.temperature ?? ''}
				onChange={(e) =>
					onChange({ ...config, temperature: e.target.value ? Number(e.target.value) : undefined })
				}
				placeholder="0.7"
			/>
		</label>
	</div>
);

export default React.memo(AIReplyEditor);

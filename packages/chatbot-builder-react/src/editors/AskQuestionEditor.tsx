import React from 'react';
import type { AskQuestionConfig } from '../types';

interface Props {
	config: AskQuestionConfig;
	onChange: (config: AskQuestionConfig) => void;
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

const AskQuestionEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Prompt
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.prompt}
				onChange={(e) => onChange({ ...config, prompt: e.target.value })}
				placeholder="What is your name?"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Variable Name
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.variableName}
				onChange={(e) => onChange({ ...config, variableName: e.target.value })}
				placeholder="user_name"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Validation Regex
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.validation ?? ''}
				onChange={(e) => onChange({ ...config, validation: e.target.value })}
				placeholder="^.+$"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Error Message
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.errorMessage ?? ''}
				onChange={(e) => onChange({ ...config, errorMessage: e.target.value })}
				placeholder="Invalid input, please try again"
			/>
		</label>
	</div>
);

export default React.memo(AskQuestionEditor);

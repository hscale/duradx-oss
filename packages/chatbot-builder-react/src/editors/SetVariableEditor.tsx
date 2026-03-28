import React from 'react';
import type { SetVariableConfig } from '../types';

interface Props {
	config: SetVariableConfig;
	onChange: (config: SetVariableConfig) => void;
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

const SetVariableEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Variable Name
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.variableName}
				onChange={(e) => onChange({ ...config, variableName: e.target.value })}
				placeholder="my_variable"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Value
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.value}
				onChange={(e) => onChange({ ...config, value: e.target.value })}
				placeholder="some value or {{expression}}"
			/>
		</label>
	</div>
);

export default React.memo(SetVariableEditor);

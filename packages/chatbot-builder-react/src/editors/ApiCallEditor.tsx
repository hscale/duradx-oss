import React from 'react';
import type { ApiCallConfig } from '../types';

interface Props {
	config: ApiCallConfig;
	onChange: (config: ApiCallConfig) => void;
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

const methods = ['GET', 'POST', 'PUT', 'DELETE'] as const;

const ApiCallEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Method
			<select
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.method}
				onChange={(e) => onChange({ ...config, method: e.target.value as ApiCallConfig['method'] })}
			>
				{methods.map((m) => (
					<option key={m} value={m}>
						{m}
					</option>
				))}
			</select>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			URL
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.url}
				onChange={(e) => onChange({ ...config, url: e.target.value })}
				placeholder="https://api.example.com/endpoint"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Headers (JSON)
			<textarea
				rows={3}
				style={{ ...inputStyle, marginTop: 4, resize: 'vertical', fontFamily: 'monospace' }}
				value={config.headers ? JSON.stringify(config.headers, null, 2) : ''}
				onChange={(e) => {
					try {
						const parsed = e.target.value ? JSON.parse(e.target.value) : undefined;
						onChange({ ...config, headers: parsed });
					} catch {
						/* allow invalid JSON while typing */
					}
				}}
				placeholder='{"Authorization": "Bearer ..."}'
			/>
		</label>

		{config.method !== 'GET' && (
			<label style={{ fontSize: 12, fontWeight: 600 }}>
				Body
				<textarea
					rows={4}
					style={{ ...inputStyle, marginTop: 4, resize: 'vertical', fontFamily: 'monospace' }}
					value={config.body ?? ''}
					onChange={(e) => onChange({ ...config, body: e.target.value })}
					placeholder='{"key": "value"}'
				/>
			</label>
		)}

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Result Variable
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.resultVariable ?? ''}
				onChange={(e) => onChange({ ...config, resultVariable: e.target.value })}
				placeholder="api_result"
			/>
		</label>
	</div>
);

export default React.memo(ApiCallEditor);

import React, { useState, useRef } from 'react';
import { useChatBuilderStore } from '../store/builder-store';
import { useHistoryStore } from '../store/history-store';
import { useValidationStore } from '../store/validation-store';
import { serializeToJson } from '../serialization/serializer';
import { deserializeFromJson } from '../serialization/deserializer';

type BuilderMode = 'select' | 'connect' | 'pan';

const styles = {
	toolbar: {
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'space-between',
		padding: '8px 16px',
		background: 'rgba(var(--color-bg-primary-rgb, 15,15,15), 0.8)',
		backdropFilter: 'blur(12px)',
		WebkitBackdropFilter: 'blur(12px)',
		borderBottom: '1px solid var(--color-border)',
		gap: '8px',
		zIndex: 10,
	},
	group: {
		display: 'flex',
		alignItems: 'center',
		gap: '4px',
	},
	btn: {
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		gap: '6px',
		height: '32px',
		padding: '0 10px',
		border: '1px solid var(--color-border)',
		borderRadius: '6px',
		background: 'transparent',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		fontSize: '12px',
		fontWeight: 500,
		whiteSpace: 'nowrap' as const,
		transition: 'background 0.12s',
	},
	btnDisabled: {
		opacity: 0.35,
		cursor: 'not-allowed',
	},
	btnActive: {
		background: 'var(--duradx-primary, #8b5cf6)',
		borderColor: 'var(--duradx-primary, #8b5cf6)',
		color: '#fff',
	},
	btnPrimary: {
		background: 'var(--duradx-primary, #8b5cf6)',
		borderColor: 'var(--duradx-primary, #8b5cf6)',
		color: '#fff',
	},
	iconBtn: {
		width: '32px',
		padding: 0,
	},
	separator: {
		width: '1px',
		height: '20px',
		background: 'var(--color-border)',
		margin: '0 4px',
	},
	badge: {
		display: 'inline-flex',
		alignItems: 'center',
		justifyContent: 'center',
		minWidth: '18px',
		height: '18px',
		borderRadius: '9px',
		fontSize: '10px',
		fontWeight: 700,
		padding: '0 5px',
		lineHeight: 1,
	},
	errorBadge: {
		background: 'rgba(239,68,68,0.15)',
		color: '#ef4444',
	},
	warningBadge: {
		background: 'rgba(245,158,11,0.15)',
		color: '#f59e0b',
	},
	dirtyDot: {
		width: '8px',
		height: '8px',
		borderRadius: '50%',
		background: '#f59e0b',
		marginLeft: '4px',
	},
	overlay: {
		position: 'fixed' as const,
		inset: 0,
		background: 'rgba(0,0,0,0.6)',
		backdropFilter: 'blur(4px)',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		zIndex: 1000,
	},
	modal: {
		background: 'var(--color-bg-primary)',
		border: '1px solid var(--color-border)',
		borderRadius: '12px',
		width: '640px',
		maxWidth: '90vw',
		maxHeight: '80vh',
		display: 'flex',
		flexDirection: 'column' as const,
		overflow: 'hidden',
	},
	modalHeader: {
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'space-between',
		padding: '14px 16px',
		borderBottom: '1px solid var(--color-border)',
		fontSize: '14px',
		fontWeight: 600,
	},
	modalBody: {
		flex: 1,
		overflow: 'auto',
		padding: '16px',
	},
	modalPre: {
		fontFamily: 'var(--duradx-font-code)',
		fontSize: '12px',
		lineHeight: 1.5,
		margin: 0,
		whiteSpace: 'pre-wrap' as const,
		wordBreak: 'break-word' as const,
	},
	modalFooter: {
		display: 'flex',
		justifyContent: 'flex-end',
		gap: '8px',
		padding: '12px 16px',
		borderTop: '1px solid var(--color-border)',
	},
};

const MODE_ICONS: Record<BuilderMode, string> = {
	select: 'M15 15l-2 5L9 9l11 4-5 2zm0 0l5 5',
	connect: 'M13 17l5-5-5-5M6 17l5-5-5-5',
	pan: 'M3 12h18M12 3v18M5 5l14 14M19 5L5 19',
};

const MODE_LABELS: Record<BuilderMode, string> = {
	select: 'Select',
	connect: 'Connect',
	pan: 'Pan',
};

function SvgIcon({ path, size = 14 }: { path: string; size?: number }) {
	return (
		<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
			<path d={path} />
		</svg>
	);
}

export default function BuilderToolbar() {
	const store = useChatBuilderStore();
	const history = useHistoryStore();
	const validation = useValidationStore();
	const fileInputRef = useRef<HTMLInputElement>(null);
	const [exportModal, setExportModal] = useState(false);
	const [exportJson, setExportJson] = useState('');

	const handleNew = () => {
		if (store.isDirty && !confirm('Discard current chatbot flow?')) return;
		store.reset();
	};

	const handleImport = () => {
		fileInputRef.current?.click();
	};

	const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
		const file = e.target.files?.[0];
		if (!file) return;
		const reader = new FileReader();
		reader.onload = () => {
			try {
				const state = deserializeFromJson(reader.result as string);
				store.loadState(state);
			} catch (err) {
				alert('Failed to import: ' + (err instanceof Error ? err.message : 'Invalid JSON'));
			}
		};
		reader.readAsText(file);
		e.target.value = '';
	};

	const handleExport = () => {
		const json = serializeToJson(store);
		setExportJson(json);
		setExportModal(true);
	};

	const handleDownload = () => {
		const json = serializeToJson(store);
		const blob = new Blob([json], { type: 'application/json' });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `${store.flow.name.replace(/\s+/g, '-').toLowerCase()}.json`;
		a.click();
		URL.revokeObjectURL(url);
	};

	const handleCopyExport = async () => {
		try {
			await navigator.clipboard.writeText(exportJson);
		} catch {
			// fallback
		}
	};

	const handleValidate = () => {
		validation.validate(store.nodes, store.edges, store.flow);
	};

	const modes: BuilderMode[] = ['select', 'connect', 'pan'];

	return (
		<>
			<div style={styles.toolbar}>
				{/* Left group */}
				<div style={styles.group}>
					<button style={styles.btn} onClick={handleNew}>
						<SvgIcon path="M12 4v16m8-8H4" />
						New
					</button>
					<button style={styles.btn} onClick={handleImport}>
						<SvgIcon path="M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-8l-4-4m0 0L8 8m4-4v12" />
						Import
					</button>
					<button style={styles.btn} onClick={handleExport}>
						<SvgIcon path="M14 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V8z" />
						Export
					</button>
					<button style={styles.btn} onClick={handleDownload}>
						<SvgIcon path="M21 15v4a2 2 0 01-2 2H5a2 2 0 01-2-2v-4m4-5l5 5 5-5m-5 5V3" />
						Download
					</button>
					<input
						ref={fileInputRef}
						type="file"
						accept=".json"
						style={{ display: 'none' }}
						onChange={handleFileChange}
					/>
				</div>

				{/* Center group */}
				<div style={styles.group}>
					<button
						style={{
							...styles.btn, ...styles.iconBtn,
							...(history.canUndo ? {} : styles.btnDisabled),
						}}
						disabled={!history.canUndo}
						onClick={() => store.undo()}
						title={history.undoLabel ? `Undo: ${history.undoLabel}` : 'Undo'}
					>
						<SvgIcon path="M3 10h10a8 8 0 018 8v2M3 10l6 6m-6-6l6-6" />
					</button>
					<button
						style={{
							...styles.btn, ...styles.iconBtn,
							...(history.canRedo ? {} : styles.btnDisabled),
						}}
						disabled={!history.canRedo}
						onClick={() => store.redo()}
						title={history.redoLabel ? `Redo: ${history.redoLabel}` : 'Redo'}
					>
						<SvgIcon path="M21 10H11a8 8 0 00-8 8v2M21 10l-6 6m6-6l-6-6" />
					</button>

					<div style={styles.separator} />

					{modes.map((m) => (
						<button
							key={m}
							style={{
								...styles.btn,
								...(store.mode === m ? styles.btnActive : {}),
							}}
							onClick={() => store.setMode(m)}
							title={MODE_LABELS[m]}
						>
							<SvgIcon path={MODE_ICONS[m]} />
							{MODE_LABELS[m]}
						</button>
					))}
				</div>

				{/* Right group */}
				<div style={styles.group}>
					<button style={styles.btn} onClick={handleValidate}>
						<SvgIcon path="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
						Validate
					</button>
					{validation.errors.length > 0 && (
						<span style={{ ...styles.badge, ...styles.errorBadge }}>
							{validation.errors.length}
						</span>
					)}
					{validation.warnings.length > 0 && (
						<span style={{ ...styles.badge, ...styles.warningBadge }}>
							{validation.warnings.length}
						</span>
					)}

					<div style={styles.separator} />

					<button style={{ ...styles.btn, ...styles.btnPrimary }}>
						<SvgIcon path="M19 21H5a2 2 0 01-2-2V5a2 2 0 012-2h11l5 5v11a2 2 0 01-2 2z" />
						Save
					</button>
					{store.isDirty && <div style={styles.dirtyDot} title="Unsaved changes" />}
				</div>
			</div>

			{/* Export Modal */}
			{exportModal && (
				<div style={styles.overlay} onClick={() => setExportModal(false)}>
					<div style={styles.modal} onClick={(e) => e.stopPropagation()}>
						<div style={styles.modalHeader}>
							<span>Export Chatbot Flow JSON</span>
							<button
								style={{ ...styles.btn, ...styles.iconBtn }}
								onClick={() => setExportModal(false)}
							>
								<SvgIcon path="M18 6L6 18M6 6l12 12" />
							</button>
						</div>
						<div style={styles.modalBody}>
							<pre style={styles.modalPre}>{exportJson}</pre>
						</div>
						<div style={styles.modalFooter}>
							<button style={styles.btn} onClick={handleCopyExport}>
								<SvgIcon path="M8 5H6a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2v-1M8 5a2 2 0 002 2h2a2 2 0 002-2M8 5a2 2 0 012-2h2a2 2 0 012 2m0 0h2a2 2 0 012 2v3m2 4H10" />
								Copy
							</button>
							<button
								style={{ ...styles.btn, ...styles.btnPrimary }}
								onClick={() => { handleDownload(); setExportModal(false); }}
							>
								<SvgIcon path="M21 15v4a2 2 0 01-2 2H5a2 2 0 01-2-2v-4m4-5l5 5 5-5m-5 5V3" />
								Download
							</button>
						</div>
					</div>
				</div>
			)}
		</>
	);
}

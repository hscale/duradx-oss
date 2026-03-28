import React, { useState, useMemo, DragEvent } from 'react';
import { getNodeTypesByCategory, NODE_CATEGORIES, type NodeTypeInfo, type NodeCategory } from '../constants';
import { useBuilderStore } from '../store/builder-store';

const styles = {
	container: {
		display: 'flex',
		flexDirection: 'column' as const,
		height: '100%',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		borderRight: '1px solid var(--color-border)',
		overflow: 'hidden',
	},
	searchWrapper: {
		padding: '12px',
		borderBottom: '1px solid var(--color-border)',
	},
	searchInput: {
		width: '100%',
		padding: '8px 12px 8px 36px',
		border: '1px solid var(--color-border)',
		borderRadius: '8px',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		fontSize: '13px',
		outline: 'none',
		boxSizing: 'border-box' as const,
		fontFamily: 'var(--duradx-font-code)',
	},
	searchContainer: {
		position: 'relative' as const,
	},
	searchIcon: {
		position: 'absolute' as const,
		left: '10px',
		top: '50%',
		transform: 'translateY(-50%)',
		opacity: 0.5,
	},
	list: {
		flex: 1,
		overflowY: 'auto' as const,
		padding: '8px 12px',
	},
	categoryHeader: {
		fontSize: '11px',
		fontWeight: 600,
		textTransform: 'uppercase' as const,
		letterSpacing: '0.05em',
		opacity: 0.5,
		margin: '12px 0 6px',
	},
	categoryDesc: {
		fontSize: '11px',
		opacity: 0.4,
		marginBottom: '6px',
	},
	item: {
		display: 'flex',
		alignItems: 'center',
		gap: '10px',
		padding: '8px 10px',
		borderRadius: '8px',
		cursor: 'grab',
		transition: 'background 0.15s',
		marginBottom: '2px',
	},
	itemHover: {
		background: 'rgba(255,255,255,0.05)',
	},
	iconCircle: {
		width: '32px',
		height: '32px',
		borderRadius: '8px',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		flexShrink: 0,
	},
	itemText: {
		flex: 1,
		minWidth: 0,
	},
	itemLabel: {
		fontSize: '13px',
		fontWeight: 500,
	},
	itemDesc: {
		fontSize: '11px',
		opacity: 0.5,
		whiteSpace: 'nowrap' as const,
		overflow: 'hidden',
		textOverflow: 'ellipsis',
	},
	empty: {
		textAlign: 'center' as const,
		padding: '24px 12px',
		opacity: 0.4,
		fontSize: '13px',
	},
};

function PaletteItem({ info }: { info: NodeTypeInfo }) {
	const [hovered, setHovered] = useState(false);
	const addNode = useBuilderStore((s) => s.addNode);

	const handleDragStart = (e: DragEvent<HTMLDivElement>) => {
		e.dataTransfer.setData('application/builder-step-type', info.type);
		e.dataTransfer.effectAllowed = 'copy';
	};

	const handleClick = () => {
		addNode(info.type);
	};

	return (
		<div
			draggable
			onDragStart={handleDragStart}
			onClick={handleClick}
			onMouseEnter={() => setHovered(true)}
			onMouseLeave={() => setHovered(false)}
			style={{ ...styles.item, ...(hovered ? styles.itemHover : {}) }}
		>
			<div style={{ ...styles.iconCircle, background: info.colorHex + '20' }}>
				<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke={info.colorHex} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
					<path d={info.icon} />
				</svg>
			</div>
			<div style={styles.itemText}>
				<div style={styles.itemLabel}>{info.label}</div>
				<div style={styles.itemDesc}>{info.description}</div>
			</div>
		</div>
	);
}

export default function NodePalette() {
	const [search, setSearch] = useState('');
	const categoryMap = useMemo(() => getNodeTypesByCategory(), []);

	const filteredMap = useMemo(() => {
		if (!search.trim()) return categoryMap;
		const q = search.toLowerCase();
		const result = new Map<NodeCategory, NodeTypeInfo[]>();
		for (const [cat, items] of categoryMap) {
			const filtered = items.filter(
				(i) => i.label.toLowerCase().includes(q) || i.description.toLowerCase().includes(q)
			);
			if (filtered.length > 0) result.set(cat, filtered);
		}
		return result;
	}, [search, categoryMap]);

	return (
		<div style={styles.container}>
			<div style={styles.searchWrapper}>
				<div style={styles.searchContainer}>
					<svg style={styles.searchIcon} width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<circle cx="11" cy="11" r="8" />
						<path d="M21 21l-4.35-4.35" />
					</svg>
					<input
						style={styles.searchInput}
						placeholder="Search nodes..."
						value={search}
						onChange={(e) => setSearch(e.target.value)}
					/>
				</div>
			</div>
			<div style={styles.list}>
				{filteredMap.size === 0 && (
					<div style={styles.empty}>No nodes match your search.</div>
				)}
				{Array.from(filteredMap).map(([category, items]) => (
					<div key={category}>
						<div style={styles.categoryHeader}>{NODE_CATEGORIES[category].label}</div>
						<div style={styles.categoryDesc}>{NODE_CATEGORIES[category].description}</div>
						{items.map((info) => (
							<PaletteItem key={info.type} info={info} />
						))}
					</div>
				))}
			</div>
		</div>
	);
}

import React, { useCallback, useMemo, useState } from 'react';
import {
	ReactFlow,
	Controls,
	Background,
	MiniMap,
	Panel,
	type NodeTypes,
	type EdgeTypes,
	type Node,
	type Edge,
	type Connection,
	type NodeChange,
	type EdgeChange,
	applyNodeChanges,
	applyEdgeChanges,
	useReactFlow
} from '@xyflow/react';
import '@xyflow/react/dist/style.css';

import BuilderNode from '../nodes/BuilderNode';
import ConditionNode from '../nodes/ConditionNode';
import ParallelNode from '../nodes/ParallelNode';
import LoopNode from '../nodes/LoopNode';
import DefaultEdge from '../edges/DefaultEdge';
import ConditionalEdge from '../edges/ConditionalEdge';

import { useBuilderStore } from '../store/builder-store';
import { toFlowNodes, toFlowEdges, fromFlowConnection } from '../serialization/flow-adapter';
import type { NodeType } from '../types';
import { NODE_SPACING_X, NODE_SPACING_Y } from '../constants';

const nodeTypes: NodeTypes = {
	builderNode: BuilderNode,
	conditionNode: ConditionNode,
	parallelNode: ParallelNode,
	loopNode: LoopNode
};

const edgeTypes: EdgeTypes = {
	defaultEdge: DefaultEdge,
	conditionalEdge: ConditionalEdge
};

// ─── Auto Layout (top-down DAG) ───────────────────────

function autoLayout(nodes: Node[], edges: Edge[]): Node[] {
	if (nodes.length === 0) return nodes;

	// Build adjacency
	const children = new Map<string, string[]>();
	const parents = new Map<string, string[]>();
	for (const n of nodes) { children.set(n.id, []); parents.set(n.id, []); }
	for (const e of edges) {
		children.get(e.source)?.push(e.target);
		parents.get(e.target)?.push(e.source);
	}

	// Find roots (no parents)
	const roots = nodes.filter((n) => (parents.get(n.id)?.length ?? 0) === 0);
	if (roots.length === 0) return nodes; // cycle — bail

	// BFS layering
	const layers: string[][] = [];
	const visited = new Set<string>();
	let queue = roots.map((n) => n.id);
	while (queue.length > 0) {
		layers.push(queue);
		queue.forEach((id) => visited.add(id));
		const next: string[] = [];
		for (const id of queue) {
			for (const child of children.get(id) ?? []) {
				if (!visited.has(child) && !next.includes(child)) next.push(child);
			}
		}
		queue = next;
	}

	// Add any unvisited nodes
	const remaining = nodes.filter((n) => !visited.has(n.id));
	if (remaining.length > 0) layers.push(remaining.map((n) => n.id));

	// Position
	const nodeMap = new Map(nodes.map((n) => [n.id, n]));
	const positioned: Node[] = [];
	for (let layer = 0; layer < layers.length; layer++) {
		const ids = layers[layer];
		const totalWidth = ids.length * NODE_SPACING_X;
		const startX = -totalWidth / 2 + NODE_SPACING_X / 2;
		for (let i = 0; i < ids.length; i++) {
			const node = nodeMap.get(ids[i]);
			if (node) {
				positioned.push({ ...node, position: { x: startX + i * NODE_SPACING_X, y: layer * NODE_SPACING_Y + 60 } });
			}
		}
	}

	return positioned;
}

// ─── Canvas Component ─────────────────────────────────

function BuilderCanvasInner() {
	const nodes = useBuilderStore((s) => s.nodes);
	const edges = useBuilderStore((s) => s.edges);
	const selectedNodeId = useBuilderStore((s) => s.selectedNodeId);
	const addNode = useBuilderStore((s) => s.addNode);
	const addEdge = useBuilderStore((s) => s.addEdge);
	const updateNodePosition = useBuilderStore((s) => s.updateNodePosition);
	const selectNode = useBuilderStore((s) => s.selectNode);
	const selectEdge = useBuilderStore((s) => s.selectEdge);
	const clearSelection = useBuilderStore((s) => s.clearSelection);
	const deleteNode = useBuilderStore((s) => s.deleteNode);
	const deleteEdge = useBuilderStore((s) => s.deleteEdge);
	const duplicateNode = useBuilderStore((s) => s.duplicateNode);
	const undo = useBuilderStore((s) => s.undo);
	const redo = useBuilderStore((s) => s.redo);
	const pan = useBuilderStore((s) => s.pan);
	const zoom = useBuilderStore((s) => s.zoom);
	const selNodeId = useBuilderStore((s) => s.selectedNodeId);
	const selEdgeId = useBuilderStore((s) => s.selectedEdgeId);

	const baseFlowNodes = useMemo(() => toFlowNodes(nodes, selectedNodeId), [nodes, selectedNodeId]);
	const baseFlowEdges = useMemo(() => toFlowEdges(edges), [edges]);

	const [localNodes, setLocalNodes] = useState<Node<any>[]>(baseFlowNodes);
	const [localEdges, setLocalEdges] = useState<Edge[]>(baseFlowEdges);

	React.useEffect(() => { setLocalNodes(baseFlowNodes); }, [baseFlowNodes]);
	React.useEffect(() => { setLocalEdges(baseFlowEdges); }, [baseFlowEdges]);

	const onNodesChange = useCallback((changes: NodeChange[]) => {
		setLocalNodes((nds) => applyNodeChanges(changes, nds));
	}, []);

	const onEdgesChange = useCallback((changes: EdgeChange[]) => {
		setLocalEdges((eds) => applyEdgeChanges(changes, eds));
	}, []);

	const onNodeDragStop = useCallback((_: any, node: Node) => {
		updateNodePosition(node.id, node.position);
	}, [updateNodePosition]);

	const onNodeClick = useCallback((_: any, node: Node) => selectNode(node.id), [selectNode]);
	const onEdgeClick = useCallback((_: any, edge: Edge) => selectEdge(edge.id), [selectEdge]);
	const onPaneClick = useCallback(() => clearSelection(), [clearSelection]);

	const onConnect = useCallback((connection: Connection) => {
		if (connection.source && connection.target) {
			const { source, target, sourceHandle, targetHandle } = fromFlowConnection(connection);
			let edgeType: 'default' | 'conditional' | 'error' = 'default';
			let label: string | undefined;
			if (sourceHandle === 'true') { edgeType = 'conditional'; label = 'True'; }
			else if (sourceHandle === 'false') { edgeType = 'conditional'; label = 'False'; }
			else if (sourceHandle === 'body') { label = 'Loop'; }
			else if (sourceHandle === 'exit') { label = 'Exit'; }
			else if (sourceHandle?.startsWith('branch-')) { label = `Branch ${parseInt(sourceHandle.split('-')[1]) + 1}`; }
			addEdge(source, target, edgeType, label, sourceHandle, targetHandle);
		}
	}, [addEdge]);

	const reactFlowInstance = useReactFlow();
	const onDrop = useCallback((event: React.DragEvent) => {
		event.preventDefault();
		const stepType = event.dataTransfer.getData('application/builder-step-type');
		console.log('[Builder] onDrop fired, stepType=', stepType, 'types=', Array.from(event.dataTransfer.types));
		if (!stepType) return;
		try {
			const position = reactFlowInstance.screenToFlowPosition({ x: event.clientX, y: event.clientY });
			console.log('[Builder] position=', position);
			addNode(stepType as NodeType, position);
		} catch (err) {
			console.error('[Builder] screenToFlowPosition error:', err);
			// Fallback: use simple offset
			const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
			addNode(stepType as NodeType, { x: event.clientX - bounds.left, y: event.clientY - bounds.top });
		}
	}, [addNode, reactFlowInstance]);

	const onDragOver = useCallback((event: React.DragEvent) => { event.preventDefault(); event.dataTransfer.dropEffect = 'move'; }, []);

	// Auto-layout handler
	const handleAutoLayout = useCallback(() => {
		const laid = autoLayout(localNodes, localEdges);
		setLocalNodes(laid);
		laid.forEach((n) => updateNodePosition(n.id, n.position));
	}, [localNodes, localEdges, updateNodePosition]);

	const onKeyDown = useCallback((event: KeyboardEvent) => {
		const mod = event.metaKey || event.ctrlKey;
		if (event.key === 'Delete' || event.key === 'Backspace') {
			if (selNodeId) deleteNode(selNodeId);
			else if (selEdgeId) deleteEdge(selEdgeId);
		}
		if (mod && event.key === 'z' && !event.shiftKey) { event.preventDefault(); undo(); }
		if (mod && event.key === 'z' && event.shiftKey) { event.preventDefault(); redo(); }
		if (event.key === 'Escape') clearSelection();
		if (mod && event.key === 'd') { event.preventDefault(); if (selNodeId) duplicateNode(selNodeId); }
		if (mod && event.key === 'l') { event.preventDefault(); handleAutoLayout(); }
	}, [selNodeId, selEdgeId, deleteNode, deleteEdge, undo, redo, clearSelection, duplicateNode, handleAutoLayout]);

	React.useEffect(() => {
		window.addEventListener('keydown', onKeyDown);
		return () => window.removeEventListener('keydown', onKeyDown);
	}, [onKeyDown]);

	return (
		<div className="workflow-builder" style={{ width: '100%', height: '100%' }}>
			<ReactFlow
				nodes={localNodes}
				edges={localEdges}
				nodeTypes={nodeTypes}
				edgeTypes={edgeTypes}
				onNodesChange={onNodesChange}
				onEdgesChange={onEdgesChange}
				onNodeDragStop={onNodeDragStop}
				onNodeClick={onNodeClick}
				onEdgeClick={onEdgeClick}
				onConnect={onConnect}
				onPaneClick={onPaneClick}
				onDrop={onDrop}
				onDragOver={onDragOver}
				fitView
				snapToGrid
				snapGrid={[20, 20] as [number, number]}
				minZoom={0.25}
				maxZoom={2}
			>
				<Controls />
				<Background gap={20} />
				<MiniMap pannable zoomable />

				{/* Auto-layout button */}
				<Panel position="top-right">
					<button
						onClick={handleAutoLayout}
						title="Auto Layout (Cmd+L)"
						style={{
							display: 'flex', alignItems: 'center', gap: 6,
							padding: '7px 14px', borderRadius: 'var(--wb-radius-md)',
							border: '1px solid var(--wb-border)',
							background: 'var(--wb-bg-glass-thick)',
							backdropFilter: 'blur(20px) saturate(1.8)',
							color: 'var(--wb-text-secondary)',
							fontSize: 'var(--wb-font-size-sm)', fontWeight: 500,
							fontFamily: 'var(--wb-font-sans)',
							cursor: 'pointer',
							boxShadow: 'var(--wb-shadow-sm)',
							transition: 'all var(--wb-transition)',
						}}
						onMouseEnter={(e) => { e.currentTarget.style.background = 'var(--wb-accent-light)'; e.currentTarget.style.color = 'var(--wb-accent)'; }}
						onMouseLeave={(e) => { e.currentTarget.style.background = 'var(--wb-bg-glass-thick)'; e.currentTarget.style.color = 'var(--wb-text-secondary)'; }}
					>
						<svg width={14} height={14} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round">
							<path d="M3 3h7v7H3zM14 3h7v7h-7zM14 14h7v7h-7zM3 14h7v7H3z" />
						</svg>
						Auto Layout
					</button>
				</Panel>
			</ReactFlow>
		</div>
	);
}

export default React.memo(BuilderCanvasInner);

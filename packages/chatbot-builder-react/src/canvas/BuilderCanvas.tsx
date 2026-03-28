import React, { useCallback, useMemo } from 'react';
import {
	ReactFlow,
	Controls,
	Background,
	MiniMap,
	type NodeTypes,
	type EdgeTypes,
	type Node,
	type Edge,
	type Connection,
} from '@xyflow/react';
import '@xyflow/react/dist/style.css';

import ChatNode from '../nodes/ChatNode';
import ButtonsNode from '../nodes/ButtonsNode';
import IntentNode from '../nodes/IntentNode';
import ConditionNode from '../nodes/ConditionNode';
import AIReplyNode from '../nodes/AIReplyNode';
import EndChatNode from '../nodes/EndChatNode';

import ChatEdge from '../edges/ChatEdge';
import ChatEdgeAnimated from '../edges/ChatEdgeAnimated';

import { useChatBuilderStore } from '../store/builder-store';
import { toFlowNodes, toFlowEdges, fromFlowConnection } from '../serialization/flow-adapter';
import type { ChatNodeType, AskButtonsConfig, IntentMatchConfig } from '../types';

const nodeTypes: NodeTypes = {
	chatNode: ChatNode,
	buttonsNode: ButtonsNode,
	intentNode: IntentNode,
	conditionNode: ConditionNode,
	aiReplyNode: AIReplyNode,
	endChatNode: EndChatNode,
};

const edgeTypes: EdgeTypes = {
	chatEdge: ChatEdge,
	chatEdgeAnimated: ChatEdgeAnimated,
};

function BuilderCanvasInner() {
	const nodes = useChatBuilderStore((s) => s.nodes);
	const edges = useChatBuilderStore((s) => s.edges);
	const selectedNodeId = useChatBuilderStore((s) => s.selectedNodeId);
	const addNode = useChatBuilderStore((s) => s.addNode);
	const addEdge = useChatBuilderStore((s) => s.addEdge);
	const updateNodePosition = useChatBuilderStore((s) => s.updateNodePosition);
	const selectNode = useChatBuilderStore((s) => s.selectNode);
	const selectEdge = useChatBuilderStore((s) => s.selectEdge);
	const clearSelection = useChatBuilderStore((s) => s.clearSelection);
	const deleteNode = useChatBuilderStore((s) => s.deleteNode);
	const deleteEdge = useChatBuilderStore((s) => s.deleteEdge);
	const duplicateNode = useChatBuilderStore((s) => s.duplicateNode);
	const undo = useChatBuilderStore((s) => s.undo);
	const redo = useChatBuilderStore((s) => s.redo);
	const pan = useChatBuilderStore((s) => s.pan);
	const zoom = useChatBuilderStore((s) => s.zoom);
	const selNodeId = useChatBuilderStore((s) => s.selectedNodeId);
	const selEdgeId = useChatBuilderStore((s) => s.selectedEdgeId);

	const flowNodes = useMemo(() => toFlowNodes(nodes, selectedNodeId), [nodes, selectedNodeId]);
	const flowEdges = useMemo(() => toFlowEdges(edges), [edges]);

	const onNodeDragStop = useCallback((_: any, node: Node) => {
		updateNodePosition(node.id, node.position);
	}, [updateNodePosition]);

	const onNodeClick = useCallback((_: any, node: Node) => {
		selectNode(node.id);
	}, [selectNode]);

	const onEdgeClick = useCallback((_: any, edge: Edge) => {
		selectEdge(edge.id);
	}, [selectEdge]);

	const onConnect = useCallback((connection: Connection) => {
		if (!connection.source || !connection.target) return;
		const { source, target, sourceHandle, targetHandle } = fromFlowConnection(connection);

		let edgeType: 'default' | 'button' | 'intent' | 'condition' = 'default';
		let label: string | undefined;

		// Auto-label button edges from sourceHandle
		if (sourceHandle?.startsWith('btn_')) {
			edgeType = 'button';
			const btnId = sourceHandle.replace('btn_', '');
			const sourceNode = nodes.find((n) => n.id === source);
			if (sourceNode?.type === 'askButtons') {
				const config = sourceNode.config as AskButtonsConfig;
				const button = config.buttons.find((b) => b.id === btnId);
				label = button?.label ?? btnId;
			} else {
				label = btnId;
			}
		}

		// Auto-label intent edges
		if (sourceHandle?.startsWith('intent_')) {
			edgeType = 'intent';
			label = sourceHandle.replace('intent_', '');
		}
		if (sourceHandle === 'fallback') {
			edgeType = 'intent';
			label = 'Fallback';
		}

		// Auto-label condition edges
		if (sourceHandle === 'true') {
			edgeType = 'condition';
			label = 'True';
		} else if (sourceHandle === 'false') {
			edgeType = 'condition';
			label = 'False';
		}

		addEdge(source, target, edgeType, label, sourceHandle, targetHandle);
	}, [addEdge, nodes]);

	const onPaneClick = useCallback(() => clearSelection(), [clearSelection]);

	const onDrop = useCallback((event: React.DragEvent) => {
		event.preventDefault();
		const nodeType = event.dataTransfer.getData('application/chatbot-node-type');
		if (!nodeType) return;
		const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
		const position = {
			x: (event.clientX - bounds.left - pan.x) / zoom,
			y: (event.clientY - bounds.top - pan.y) / zoom,
		};
		addNode(nodeType as ChatNodeType, position);
	}, [addNode, pan, zoom]);

	const onDragOver = useCallback((event: React.DragEvent) => {
		event.preventDefault();
		event.dataTransfer.dropEffect = 'move';
	}, []);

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
	}, [selNodeId, selEdgeId, deleteNode, deleteEdge, undo, redo, clearSelection, duplicateNode]);

	React.useEffect(() => {
		window.addEventListener('keydown', onKeyDown);
		return () => window.removeEventListener('keydown', onKeyDown);
	}, [onKeyDown]);

	return (
		<div style={{ width: '100%', height: '100%' }} onDrop={onDrop} onDragOver={onDragOver}>
			<ReactFlow
				nodes={flowNodes}
				edges={flowEdges}
				nodeTypes={nodeTypes}
				edgeTypes={edgeTypes}
				onNodeDragStop={onNodeDragStop}
				onNodeClick={onNodeClick}
				onEdgeClick={onEdgeClick}
				onConnect={onConnect}
				onPaneClick={onPaneClick}
				fitView
				snapToGrid
				snapGrid={[20, 20] as [number, number]}
				minZoom={0.25}
				maxZoom={2}
			>
				<Controls />
				<Background gap={20} />
				<MiniMap pannable zoomable />
			</ReactFlow>
		</div>
	);
}

export default React.memo(BuilderCanvasInner);

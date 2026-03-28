<script lang="ts">
	import { SvelteFlow, Controls, Background, MiniMap, type NodeTypes, type EdgeTypes, type Node, type Edge } from '@xyflow/svelte';
	import '@xyflow/svelte/dist/style.css';

	import BuilderNodeComponent from '../nodes/BuilderNode.svelte';
	import ConditionNodeComponent from '../nodes/ConditionNode.svelte';
	import ParallelNodeComponent from '../nodes/ParallelNode.svelte';
	import LoopNodeComponent from '../nodes/LoopNode.svelte';
	import DefaultEdgeComponent from '../edges/DefaultEdge.svelte';
	import ConditionalEdgeComponent from '../edges/ConditionalEdge.svelte';

	import { builderStore } from '../store/builder-store.svelte';
	import { toFlowNodes, toFlowEdges, fromFlowConnection } from '../serialization/flow-adapter';
	import type { StepType } from '../types';

	const nodeTypes: NodeTypes = {
		builderNode: BuilderNodeComponent as any,
		conditionNode: ConditionNodeComponent as any,
		parallelNode: ParallelNodeComponent as any,
		loopNode: LoopNodeComponent as any
	};

	const edgeTypes: EdgeTypes = {
		defaultEdge: DefaultEdgeComponent as any,
		conditionalEdge: ConditionalEdgeComponent as any
	};

	// Derive flow nodes/edges from builder state
	const flowNodes = $derived(toFlowNodes(builderStore.nodes, builderStore.state.selectedNodeId));
	const flowEdges = $derived(toFlowEdges(builderStore.edges));

	// Handle node position changes
	function handleNodeDragStop({ targetNode }: { targetNode: Node | null; nodes: Node[]; event: MouseEvent | TouchEvent }) {
		if (targetNode) {
			builderStore.updateNodePosition(targetNode.id, targetNode.position);
		}
	}

	// Handle node click → select
	function handleNodeClick({ node }: { node: Node; event: MouseEvent | TouchEvent }) {
		builderStore.selectNode(node.id);
	}

	// Handle edge click → select
	function handleEdgeClick({ edge }: { edge: Edge; event: MouseEvent }) {
		builderStore.selectEdge(edge.id);
	}

	// Handle new connection
	function handleConnect(connection: any) {
		if (connection?.source && connection?.target) {
			const { source, target, sourceHandle, targetHandle } = fromFlowConnection(connection);

			// Auto-label edges from condition/loop handles
			let edgeType: 'default' | 'conditional' | 'error' = 'default';
			let label: string | undefined;

			if (sourceHandle === 'true') {
				edgeType = 'conditional';
				label = 'True';
			} else if (sourceHandle === 'false') {
				edgeType = 'conditional';
				label = 'False';
			} else if (sourceHandle === 'body') {
				label = 'Loop';
			} else if (sourceHandle === 'exit') {
				label = 'Exit';
			} else if (sourceHandle?.startsWith('branch-')) {
				label = `Branch ${parseInt(sourceHandle.split('-')[1]) + 1}`;
			}

			builderStore.addEdge(source, target, edgeType, label, sourceHandle, targetHandle);
		}
	}

	// Handle pane click → deselect
	function handlePaneClick() {
		builderStore.clearSelection();
	}

	// Handle drop from palette
	function handleDrop(event: DragEvent) {
		event.preventDefault();
		const stepType = event.dataTransfer?.getData('application/builder-step-type');
		if (!stepType) return;

		const target = event.currentTarget as HTMLElement;
		const bounds = target.getBoundingClientRect();
		const position = {
			x: (event.clientX - bounds.left - builderStore.pan.x) / builderStore.zoom,
			y: (event.clientY - bounds.top - builderStore.pan.y) / builderStore.zoom
		};

		builderStore.addNode(stepType as StepType, position);
	}

	function handleDragOver(event: DragEvent) {
		event.preventDefault();
		if (event.dataTransfer) {
			event.dataTransfer.dropEffect = 'move';
		}
	}

	// Handle keyboard
	function handleKeydown(event: KeyboardEvent) {
		const mod = event.metaKey || event.ctrlKey;

		if (event.key === 'Delete' || event.key === 'Backspace') {
			if (builderStore.state.selectedNodeId) {
				builderStore.deleteNode(builderStore.state.selectedNodeId);
			} else if (builderStore.state.selectedEdgeId) {
				builderStore.deleteEdge(builderStore.state.selectedEdgeId);
			}
		}

		if (mod && event.key === 'z' && !event.shiftKey) {
			event.preventDefault();
			builderStore.undo();
		}
		if (mod && event.key === 'z' && event.shiftKey) {
			event.preventDefault();
			builderStore.redo();
		}
		if (event.key === 'Escape') {
			builderStore.clearSelection();
		}
		if (mod && event.key === 'd') {
			event.preventDefault();
			if (builderStore.state.selectedNodeId) {
				builderStore.duplicateNode(builderStore.state.selectedNodeId);
			}
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	class="builder-canvas-wrapper"
	ondrop={handleDrop}
	ondragover={handleDragOver}
>
	<SvelteFlow
		nodes={flowNodes}
		edges={flowEdges}
		{nodeTypes}
		{edgeTypes}
		fitView
		snapGrid={[20, 20]}
		minZoom={0.25}
		maxZoom={2}
		onnodedragstop={handleNodeDragStop}
		onnodeclick={handleNodeClick}
		onedgeclick={handleEdgeClick}
		onconnect={handleConnect}
		onpaneclick={handlePaneClick}
	>
		<Controls />
		<Background gap={20} />
		<MiniMap
			pannable
			zoomable
		/>
	</SvelteFlow>
</div>

<style>
	.builder-canvas-wrapper {
		width: 100%;
		height: 100%;
		position: relative;
	}

	/* Override xyflow styles for Apple 2026 aesthetic */
	.builder-canvas-wrapper :global(.svelte-flow) {
		background: transparent;
	}

	.builder-canvas-wrapper :global(.svelte-flow__background) {
		opacity: 0.4;
	}

	:global(.dark) .builder-canvas-wrapper :global(.svelte-flow__background) {
		opacity: 0.2;
	}

	/* Controls styling */
	.builder-canvas-wrapper :global(.svelte-flow__controls) {
		border-radius: 12px;
		overflow: hidden;
		border: 1px solid rgba(0, 0, 0, 0.08);
		box-shadow: 0 4px 12px rgba(0, 0, 0, 0.06);
		background: rgba(255, 255, 255, 0.9);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
	}

	:global(.dark) .builder-canvas-wrapper :global(.svelte-flow__controls) {
		background: rgba(30, 41, 59, 0.9);
		border-color: rgba(255, 255, 255, 0.08);
	}

	.builder-canvas-wrapper :global(.svelte-flow__controls button) {
		border: none;
		background: transparent;
		width: 32px;
		height: 32px;
	}

	.builder-canvas-wrapper :global(.svelte-flow__controls button:hover) {
		background: rgba(124, 58, 237, 0.1);
	}

	:global(.dark) .builder-canvas-wrapper :global(.svelte-flow__controls button) {
		fill: #94a3b8;
	}

	:global(.dark) .builder-canvas-wrapper :global(.svelte-flow__controls button:hover) {
		background: rgba(139, 92, 246, 0.2);
	}

	/* MiniMap styling */
	.builder-canvas-wrapper :global(.svelte-flow__minimap) {
		border-radius: 12px;
		overflow: hidden;
		border: 1px solid rgba(0, 0, 0, 0.08);
		box-shadow: 0 4px 12px rgba(0, 0, 0, 0.06);
		background: rgba(255, 255, 255, 0.9);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
	}

	:global(.dark) .builder-canvas-wrapper :global(.svelte-flow__minimap) {
		background: rgba(30, 41, 59, 0.9);
		border-color: rgba(255, 255, 255, 0.08);
	}

	/* Connection line */
	.builder-canvas-wrapper :global(.svelte-flow__connection-line) {
		stroke: #7c3aed;
		stroke-width: 2;
	}
</style>

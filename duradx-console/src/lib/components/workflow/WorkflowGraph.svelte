<script lang="ts">
	import type { Step } from '$types/workflow';
	import type { Workflow } from '$types/workflow';
	import type { DagNodeInfo } from '$api/types';

	interface Props {
		workflow: Workflow;
		steps: Step[];
		dagNodes?: DagNodeInfo[] | null;
		class?: string;
	}

	const { workflow, steps, dagNodes = null, class: className = '' }: Props = $props();

	// ─── Types ───────────────────────────────────────────────────────────────

	interface GraphNode {
		id: string;
		step: Step | null;
		kind: 'start' | 'step' | 'end';
		label: string;
		groupRow: number;
		groupCol: number;
		colSpan: number;
		x: number;
		y: number;
		w: number;
		h: number;
	}

	interface GraphEdge {
		fromId: string;
		toId: string;
		x1: number;
		y1: number;
		x2: number;
		y2: number;
		dashed: boolean;
	}

	// ─── Layout constants ────────────────────────────────────────────────────

	const NODE_W = 200;
	const NODE_H = 64;
	const H_GAP = 32;
	const V_GAP = 56;
	const PAD   = 24;

	// ─── Dark mode detection ─────────────────────────────────────────────────

	let isDark = $state(false);

	$effect(() => {
		if (typeof document === 'undefined') return;

		isDark = document.documentElement.classList.contains('dark');

		const observer = new MutationObserver(() => {
			isDark = document.documentElement.classList.contains('dark');
		});
		observer.observe(document.documentElement, { attributeFilter: ['class'] });
		return () => observer.disconnect();
	});

	// ─── Color palette ────────────────────────────────────────────────────────

	const c = $derived({
		canvasBg:        isDark ? '#111827'   : '#f9fafb',
		edgeSolid:       isDark ? '#4b5563'   : '#d1d5db',
		edgeDashed:      isDark ? '#6b7280'   : '#9ca3af',
		nodeFill:        isDark ? '#1f2937'   : '#ffffff',
		selStart:        isDark ? '#1e3a5f'   : '#eff6ff',
		selEnd:          isDark ? '#1f2937'   : '#f9fafb',
		selFailed:       isDark ? '#450a0a'   : '#fef2f2',
		selRetrying:     isDark ? '#422006'   : '#fefce8',
		selPending:      isDark ? '#1c1917'   : '#f9fafb',
		selSuccess:      isDark ? '#052e16'   : '#f0fdf4',
		selRunning:      isDark ? '#1e3a5f'   : '#eff6ff',
		labelPrimary:    isDark ? '#f9fafb'   : '#111827',
		labelMuted:      isDark ? '#9ca3af'   : '#6b7280',
		badgeFill:       isDark ? '#374151'   : '#f3f4f6',
		badgeStroke:     isDark ? '#4b5563'   : '#e5e7eb',
		badgeText:       isDark ? '#9ca3af'   : '#6b7280',
		childFill:       isDark ? '#1e3a5f'   : '#eff6ff',
		childStroke:     isDark ? '#1d4ed8'   : '#bfdbfe',
		childText:       isDark ? '#60a5fa'   : '#3b82f6',
	});

	// ─── Sequential: time-based parallel detection ──────────────────────────

	function buildRowsSequential(steps: Step[]): Step[][] {
		if (steps.length === 0) return [];

		const rows: Step[][] = [];
		let currentRow: Step[] = [steps[0]];

		for (let i = 1; i < steps.length; i++) {
			const prev = steps[i - 1];
			const curr = steps[i];

			const prevEnd   = prev.completedAt?.getTime() ?? null;
			const currStart = curr.startedAt?.getTime() ?? null;

			const parallel =
				prevEnd !== null &&
				currStart !== null &&
				currStart < prevEnd;

			if (parallel) {
				currentRow.push(curr);
			} else {
				rows.push(currentRow);
				currentRow = [curr];
			}
		}
		rows.push(currentRow);
		return rows;
	}

	// ─── DAG: dependency-based topological layering ─────────────────────────

	function buildRowsDag(steps: Step[], dagNodes: DagNodeInfo[]): Step[][] {
		// Build a map from node ID to step (match via stepIdText)
		const stepByNodeId = new Map<string, Step>();
		for (const step of steps) {
			const nodeId = step.stepIdText ?? step.name;
			// Skip the internal __dag_meta__ step
			if (nodeId === '__dag_meta__') continue;
			stepByNodeId.set(nodeId, step);
		}

		// Build dependency map and compute topological depth
		const depsMap = new Map<string, string[]>();
		const allIds = new Set<string>();
		for (const node of dagNodes) {
			depsMap.set(node.id, node.depends_on ?? []);
			allIds.add(node.id);
		}

		// Compute depth for each node (longest path from root)
		const depth = new Map<string, number>();
		function getDepth(id: string): number {
			if (depth.has(id)) return depth.get(id)!;
			const deps = depsMap.get(id) ?? [];
			const d = deps.length === 0 ? 0 : Math.max(...deps.map(getDepth)) + 1;
			depth.set(id, d);
			return d;
		}
		for (const id of allIds) getDepth(id);

		// Group nodes by depth into rows
		const maxDepth = Math.max(0, ...Array.from(depth.values()));
		const rows: Step[][] = [];
		for (let d = 0; d <= maxDepth; d++) {
			const row: Step[] = [];
			for (const [id, dd] of depth) {
				if (dd === d) {
					const step = stepByNodeId.get(id);
					if (step) row.push(step);
				}
			}
			if (row.length > 0) rows.push(row);
		}

		return rows;
	}

	// ─── Graph construction ──────────────────────────────────────────────────

	const isDag = $derived(dagNodes !== null && dagNodes.length > 0);

	const graph = $derived.by(() => {
		// Filter out __dag_meta__ step from display
		const displaySteps = isDag
			? steps.filter(s => s.stepIdText !== '__dag_meta__' && s.name !== '__dag_meta__')
			: steps;

		const rows = isDag
			? buildRowsDag(displaySteps, dagNodes!)
			: buildRowsSequential(displaySteps);

		const allRows: (Step[] | null)[] = [null, ...rows, null];

		const nodes: GraphNode[] = [];
		const edges: GraphEdge[] = [];

		const maxCols = Math.max(1, ...rows.map((r) => r.length));
		const totalW = maxCols * NODE_W + (maxCols - 1) * H_GAP + PAD * 2;

		for (let rowIdx = 0; rowIdx < allRows.length; rowIdx++) {
			const rowDef = allRows[rowIdx];
			const isStart = rowIdx === 0;
			const isEnd   = rowIdx === allRows.length - 1;

			if (isStart || isEnd) {
				const nodeId = isStart ? 'node-start' : 'node-end';
				const label  = isStart
					? workflow.workflowName
					: (workflow.isRunning ? 'Running…' : workflow.status);
				const nodeW = NODE_W;
				const x = (totalW - nodeW) / 2;
				const y = PAD + rowIdx * (NODE_H + V_GAP);
				nodes.push({
					id: nodeId, step: null,
					kind: isStart ? 'start' : 'end',
					label,
					groupRow: rowIdx, groupCol: 0, colSpan: 1,
					x, y, w: nodeW, h: NODE_H
				});
			} else {
				const stepRow = rowDef as Step[];
				const colCount = stepRow.length;
				const rowTotalW = colCount * NODE_W + (colCount - 1) * H_GAP;
				const rowStartX = (totalW - rowTotalW) / 2;

				for (let colIdx = 0; colIdx < stepRow.length; colIdx++) {
					const step = stepRow[colIdx];
					const x = rowStartX + colIdx * (NODE_W + H_GAP);
					const y = PAD + rowIdx * (NODE_H + V_GAP);
					nodes.push({
						id: `node-step-${step.stepIdText ?? step.id}`,
						step, kind: 'step', label: step.name,
						groupRow: rowIdx, groupCol: colIdx, colSpan: colCount,
						x, y, w: NODE_W, h: NODE_H
					});
				}
			}
		}

		// Build edges
		if (isDag) {
			buildDagEdges(nodes, dagNodes!, edges);
		} else {
			buildSequentialEdges(nodes, allRows, edges);
		}

		const canvasH = PAD + allRows.length * (NODE_H + V_GAP) - V_GAP + PAD;
		return { nodes, edges, totalW, canvasH };
	});

	// ─── Edge builders ───────────────────────────────────────────────────────

	function buildSequentialEdges(
		nodes: GraphNode[],
		allRows: (Step[] | null)[],
		edges: GraphEdge[]
	): void {
		const byRow = new Map<number, GraphNode[]>();
		for (const n of nodes) {
			const list = byRow.get(n.groupRow) ?? [];
			list.push(n);
			byRow.set(n.groupRow, list);
		}

		const totalRows = allRows.length;
		for (let rowIdx = 0; rowIdx < totalRows - 1; rowIdx++) {
			const fromNodes = byRow.get(rowIdx) ?? [];
			const toNodes   = byRow.get(rowIdx + 1) ?? [];

			for (const from of fromNodes) {
				for (const to of toNodes) {
					const shouldDraw =
						fromNodes.length === 1 ||
						toNodes.length === 1 ||
						from.groupCol === to.groupCol;

					if (!shouldDraw) continue;

					edges.push({
						fromId: from.id,
						toId: to.id,
						x1: from.x + from.w / 2,
						y1: from.y + from.h,
						x2: to.x + to.w / 2,
						y2: to.y,
						dashed: to.step?.isPending ?? false,
					});
				}
			}
		}
	}

	function buildDagEdges(
		nodes: GraphNode[],
		dagNodeInfos: DagNodeInfo[],
		edges: GraphEdge[]
	): void {
		// Build a lookup from node ID → GraphNode
		const nodeById = new Map<string, GraphNode>();
		for (const n of nodes) {
			if (n.step) {
				const key = n.step.stepIdText ?? String(n.step.id);
				nodeById.set(key, n);
			}
		}

		const startNode = nodes.find(n => n.kind === 'start');
		const endNode = nodes.find(n => n.kind === 'end');

		// Find root nodes (no deps) and leaf nodes (no one depends on them)
		const allIds = new Set(dagNodeInfos.map(n => n.id));
		const hasIncoming = new Set<string>();
		for (const info of dagNodeInfos) {
			for (const dep of info.depends_on ?? []) {
				hasIncoming.add(info.id);
			}
		}
		const dependedOn = new Set<string>();
		for (const info of dagNodeInfos) {
			for (const dep of info.depends_on ?? []) {
				dependedOn.add(dep);
			}
		}
		const roots = dagNodeInfos.filter(n => (n.depends_on ?? []).length === 0);
		const leaves = dagNodeInfos.filter(n => !dependedOn.has(n.id));

		// Start → root nodes
		if (startNode) {
			for (const root of roots) {
				const target = nodeById.get(root.id);
				if (target) {
					edges.push({
						fromId: startNode.id,
						toId: target.id,
						x1: startNode.x + startNode.w / 2,
						y1: startNode.y + startNode.h,
						x2: target.x + target.w / 2,
						y2: target.y,
						dashed: target.step?.isPending ?? false,
					});
				}
			}
		}

		// Dependency edges between nodes
		for (const info of dagNodeInfos) {
			const toNode = nodeById.get(info.id);
			if (!toNode) continue;

			for (const depId of info.depends_on ?? []) {
				const fromNode = nodeById.get(depId);
				if (!fromNode) continue;

				edges.push({
					fromId: fromNode.id,
					toId: toNode.id,
					x1: fromNode.x + fromNode.w / 2,
					y1: fromNode.y + fromNode.h,
					x2: toNode.x + toNode.w / 2,
					y2: toNode.y,
					dashed: toNode.step?.isPending ?? false,
				});
			}
		}

		// Leaf nodes → end
		if (endNode) {
			for (const leaf of leaves) {
				const source = nodeById.get(leaf.id);
				if (source) {
					edges.push({
						fromId: source.id,
						toId: endNode.id,
						x1: source.x + source.w / 2,
						y1: source.y + source.h,
						x2: endNode.x + endNode.w / 2,
						y2: endNode.y,
						dashed: false,
					});
				}
			}
		}
	}

	// ─── Selected node ────────────────────────────────────────────────────────

	let selectedId = $state<string | null>(null);

	const selectedNode = $derived(
		selectedId ? graph.nodes.find((n) => n.id === selectedId) ?? null : null
	);

	function selectNode(id: string): void {
		selectedId = selectedId === id ? null : id;
	}

	// ─── Node color helpers ───────────────────────────────────────────────────

	function nodeStroke(node: GraphNode): string {
		if (node.kind === 'start') return '#3b82f6';
		if (node.kind === 'end') {
			if (!workflow.isRunning) {
				if (workflow.status === 'SUCCESS')   return '#22c55e';
				if (workflow.status === 'ERROR')     return '#ef4444';
				if (workflow.status === 'CANCELLED') return '#f97316';
			}
			return '#6b7280';
		}
		const s = node.step!;
		if (s.isFailed)   return '#ef4444';
		if (s.isRetrying) return '#eab308';
		if (s.isPending)  return '#9ca3af';
		if (s.isSuccess)  return '#22c55e';
		return '#3b82f6';
	}

	function nodeFill(node: GraphNode): string {
		if (selectedId === node.id) {
			if (node.kind === 'start') return c.selStart;
			if (node.kind === 'end')   return c.selEnd;
			const s = node.step!;
			if (s.isFailed)   return c.selFailed;
			if (s.isRetrying) return c.selRetrying;
			if (s.isPending)  return c.selPending;
			if (s.isSuccess)  return c.selSuccess;
			return c.selRunning;
		}
		return c.nodeFill;
	}

	function statusDot(node: GraphNode): string {
		if (node.kind === 'start') return '#3b82f6';
		if (node.kind === 'end') {
			if (!workflow.isRunning) {
				if (workflow.status === 'SUCCESS') return '#22c55e';
				if (workflow.status === 'ERROR')   return '#ef4444';
			}
			return '#6b7280';
		}
		const s = node.step!;
		if (s.isFailed)   return '#ef4444';
		if (s.isRetrying) return '#eab308';
		if (s.isPending)  return '#9ca3af';
		if (s.isSuccess)  return '#22c55e';
		return '#3b82f6';
	}

	// ─── Formatting helpers ───────────────────────────────────────────────────

	function formatDuration(step: Step): string {
		if (!step.duration) return '';
		const ms = step.duration;
		if (ms < 1000) return `${ms}ms`;
		if (ms < 60000) return `${(ms / 1000).toFixed(1)}s`;
		const m = Math.floor(ms / 60000);
		const s = Math.floor((ms % 60000) / 1000);
		return `${m}m ${s}s`;
	}

	function stepStatusLabel(step: Step): string {
		if (step.isFailed)   return 'Failed';
		if (step.isRetrying) return 'Retrying';
		if (step.isPending)  return 'Pending';
		if (step.isSuccess)  return 'Success';
		return 'Running';
	}

	function formatOutput(value: unknown): string {
		if (value === null || value === undefined) return '—';
		if (typeof value === 'string') {
			try {
				return JSON.stringify(JSON.parse(value), null, 2);
			} catch {
				return value;
			}
		}
		return JSON.stringify(value, null, 2);
	}
</script>

<div class="relative {className}">
	<div class="flex flex-col gap-0 lg:flex-row lg:gap-6">
		<!-- ── Graph canvas ── -->
		<div class="min-w-0 flex-1 overflow-x-auto rounded-lg border border-gray-200 bg-gray-50 dark:border-gray-700 dark:bg-gray-900/40">
			{#if steps.length === 0 && !workflow.isRunning}
				<div class="flex h-48 items-center justify-center text-sm text-gray-400 dark:text-gray-500">
					No steps recorded
				</div>
			{:else}
				<svg
					width={graph.totalW}
					height={graph.canvasH}
					viewBox="0 0 {graph.totalW} {graph.canvasH}"
					class="block"
					role="img"
					aria-label="Workflow execution graph"
				>
					<defs>
						<marker id="arrow-solid-light" markerWidth="8" markerHeight="8" refX="6" refY="3" orient="auto">
							<path d="M0,0 L0,6 L8,3 z" fill="#d1d5db" />
						</marker>
						<marker id="arrow-dashed-light" markerWidth="8" markerHeight="8" refX="6" refY="3" orient="auto">
							<path d="M0,0 L0,6 L8,3 z" fill="#9ca3af" />
						</marker>
						<marker id="arrow-solid-dark" markerWidth="8" markerHeight="8" refX="6" refY="3" orient="auto">
							<path d="M0,0 L0,6 L8,3 z" fill="#4b5563" />
						</marker>
						<marker id="arrow-dashed-dark" markerWidth="8" markerHeight="8" refX="6" refY="3" orient="auto">
							<path d="M0,0 L0,6 L8,3 z" fill="#6b7280" />
						</marker>
					</defs>

					<!-- Edges -->
					{#each graph.edges as edge (edge.fromId + '-' + edge.toId)}
						{@const midY = (edge.y1 + edge.y2) / 2}
						{@const arrowId = edge.dashed
							? (isDark ? 'url(#arrow-dashed-dark)' : 'url(#arrow-dashed-light)')
							: (isDark ? 'url(#arrow-solid-dark)'  : 'url(#arrow-solid-light)')}
						<path
							d="M {edge.x1} {edge.y1} C {edge.x1} {midY}, {edge.x2} {midY}, {edge.x2} {edge.y2}"
							fill="none"
							stroke={edge.dashed ? c.edgeDashed : c.edgeSolid}
							stroke-width="1.5"
							stroke-dasharray={edge.dashed ? '5 4' : 'none'}
							marker-end={arrowId}
						/>
					{/each}

					<!-- Nodes -->
					{#each graph.nodes as node (node.id)}
						{@const isSelected = selectedId === node.id}
						{@const stroke = nodeStroke(node)}
						{@const fill = nodeFill(node)}
						{@const dot = statusDot(node)}
						{@const r = node.kind === 'start' || node.kind === 'end' ? 10 : 6}
						{@const isRunning = node.kind === 'step' && node.step
							&& !node.step.isSuccess && !node.step.isFailed && !node.step.isPending}

						<g
							role="button"
							tabindex="0"
							aria-pressed={isSelected}
							aria-label={node.label}
							style="cursor: pointer;"
							onclick={() => selectNode(node.id)}
							onkeydown={(e) => e.key === 'Enter' && selectNode(node.id)}
						>
							{#if isSelected}
								<rect
									x={node.x - 2}
									y={node.y - 2}
									width={node.w + 4}
									height={node.h + 4}
									rx={r + 2}
									ry={r + 2}
									fill="none"
									stroke={stroke}
									stroke-width="2"
									opacity="0.25"
								/>
							{/if}

							<rect
								x={node.x}
								y={node.y}
								width={node.w}
								height={node.h}
								rx={r}
								ry={r}
								fill={fill}
								stroke={stroke}
								stroke-width={isSelected ? 2 : 1.5}
							/>

							<circle
								cx={node.x + 16}
								cy={node.y + node.h / 2}
								r="5"
								fill={dot}
							/>

							{#if node.step?.isRetrying || isRunning}
								<circle
									cx={node.x + 16}
									cy={node.y + node.h / 2}
									r="8"
									fill="none"
									stroke={dot}
									stroke-width="1"
									opacity="0.4"
								>
									<animate attributeName="r" values="6;10;6" dur="2s" repeatCount="indefinite" />
									<animate attributeName="opacity" values="0.6;0;0.6" dur="2s" repeatCount="indefinite" />
								</circle>
							{/if}

							<text
								x={node.x + 30}
								y={node.y + (node.h / 2) - 6}
								font-size="12"
								font-weight="600"
								fill={c.labelPrimary}
							>
								{node.label.length > 22 ? node.label.slice(0, 20) + '…' : node.label}
							</text>

							{#if node.step}
								{@const dur = formatDuration(node.step)}
								<text
									x={node.x + 30}
									y={node.y + (node.h / 2) + 10}
									font-size="10"
									fill={stroke}
								>
									{dur ? `${stepStatusLabel(node.step)} · ${dur}` : stepStatusLabel(node.step)}
								</text>
							{:else if node.kind === 'start'}
								<text
									x={node.x + 30}
									y={node.y + (node.h / 2) + 10}
									font-size="10"
									fill={c.labelMuted}
								>
									Workflow start
								</text>
							{:else}
								<text
									x={node.x + 30}
									y={node.y + (node.h / 2) + 10}
									font-size="10"
									fill={stroke}
								>
									{workflow.isRunning ? 'In progress…' : `Workflow ${node.label.toLowerCase()}`}
								</text>
							{/if}

							{#if node.step}
								<rect
									x={node.x + node.w - 30}
									y={node.y + 6}
									width="24"
									height="14"
									rx="7"
									fill={c.badgeFill}
									stroke={c.badgeStroke}
									stroke-width="1"
								/>
								<text
									x={node.x + node.w - 18}
									y={node.y + 16}
									font-size="9"
									text-anchor="middle"
									fill={c.badgeText}
								>
									#{node.step.id}
								</text>
							{/if}

							{#if node.step?.childWorkflowId}
								<rect
									x={node.x + 30}
									y={node.y + node.h - 18}
									width="80"
									height="14"
									rx="7"
									fill={c.childFill}
									stroke={c.childStroke}
									stroke-width="1"
								/>
								<text
									x={node.x + 70}
									y={node.y + node.h - 8}
									font-size="9"
									text-anchor="middle"
									fill={c.childText}
								>
									child workflow
								</text>
							{/if}
						</g>
					{/each}
				</svg>
			{/if}
		</div>

		<!-- ── Detail panel ── -->
		{#if selectedNode}
			<div class="w-full shrink-0 overflow-hidden rounded-lg border border-gray-200 bg-white dark:border-gray-700 dark:bg-gray-800 lg:w-72">
				<div class="flex items-center justify-between border-b border-gray-200 px-4 py-3 dark:border-gray-700">
					<h3 class="text-sm font-semibold text-gray-900 dark:text-white">
						{#if selectedNode.kind === 'start'}Workflow Start
						{:else if selectedNode.kind === 'end'}Workflow End
						{:else}Step Details
						{/if}
					</h3>
					<button
						type="button"
						onclick={() => (selectedId = null)}
						class="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700 dark:hover:text-gray-300"
						aria-label="Close detail panel"
					>
						<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
							<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
						</svg>
					</button>
				</div>

				{#if selectedNode.step}
					{@const step = selectedNode.step}
					{@const statusColor = step.isFailed
						? 'text-red-600 dark:text-red-400'
						: step.isSuccess
							? 'text-green-600 dark:text-green-400'
							: step.isRetrying
								? 'text-yellow-600 dark:text-yellow-400'
								: step.isPending
									? 'text-gray-500 dark:text-gray-400'
									: 'text-violet-600 dark:text-violet-400'}

					<div class="space-y-4 p-4">
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Name</p>
							<p class="break-all text-sm font-medium text-gray-900 dark:text-white">{step.name}</p>
						</div>

						<div class="flex gap-4">
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Step ID</p>
								<p class="font-mono text-sm text-gray-900 dark:text-white">#{step.id}</p>
							</div>
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Status</p>
								<p class="text-sm font-medium {statusColor}">{stepStatusLabel(step)}</p>
							</div>
						</div>

						{#if step.stepIdText}
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Node ID</p>
								<p class="font-mono text-sm text-gray-900 dark:text-white">{step.stepIdText}</p>
							</div>
						{/if}

						{#if step.duration}
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Duration</p>
								<p class="text-sm text-gray-900 dark:text-white">{formatDuration(step)}</p>
							</div>
						{/if}

						{#if step.startedAt}
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Started at</p>
								<p class="font-mono text-xs text-gray-600 dark:text-gray-300">
									{step.startedAt.toLocaleString()}
								</p>
							</div>
						{/if}

						{#if step.completedAt}
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Completed at</p>
								<p class="font-mono text-xs text-gray-600 dark:text-gray-300">
									{step.completedAt.toLocaleString()}
								</p>
							</div>
						{/if}

						{#if step.childWorkflowId}
							<div>
								<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Child Workflow</p>
								<a
									href="/workflows/{encodeURIComponent(step.childWorkflowId)}"
									class="break-all font-mono text-xs text-violet-600 hover:underline dark:text-violet-400"
								>
									{step.childWorkflowId}
								</a>
							</div>
						{/if}

						{#if step.error}
							<div>
								<p class="mb-1 text-xs text-gray-400 dark:text-gray-500">Error</p>
								<pre class="overflow-x-auto rounded bg-red-50 p-2 text-xs text-red-700 dark:bg-red-900/20 dark:text-red-300">{step.error}</pre>
							</div>
						{/if}

						{#if step.output !== null && step.output !== undefined}
							<div>
								<p class="mb-1 text-xs text-gray-400 dark:text-gray-500">Output</p>
								<pre class="max-h-48 overflow-auto rounded border border-gray-200 bg-gray-50 p-2 text-xs text-gray-800 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-200">{formatOutput(step.output)}</pre>
							</div>
						{/if}
					</div>

				{:else if selectedNode.kind === 'start'}
					<div class="space-y-4 p-4">
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Workflow Name</p>
							<p class="text-sm font-medium text-gray-900 dark:text-white">{workflow.workflowName}</p>
						</div>
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Workflow ID</p>
							<p class="break-all font-mono text-xs text-gray-600 dark:text-gray-300">{workflow.workflowId}</p>
						</div>
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Created at</p>
							<p class="font-mono text-xs text-gray-600 dark:text-gray-300">{workflow.createdAt.toLocaleString()}</p>
						</div>
					</div>

				{:else}
					<div class="space-y-4 p-4">
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Final Status</p>
							<p class="text-sm font-medium
								{workflow.status === 'SUCCESS'   ? 'text-green-600 dark:text-green-400'  : ''}
								{workflow.status === 'ERROR'     ? 'text-red-600 dark:text-red-400'      : ''}
								{workflow.status === 'RUNNING'   ? 'text-violet-600 dark:text-violet-400'    : ''}
								{workflow.status === 'CANCELLED' ? 'text-orange-600 dark:text-orange-400': ''}
							">
								{workflow.status}
							</p>
						</div>
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Total Steps</p>
							<p class="text-sm text-gray-900 dark:text-white">{steps.length}</p>
						</div>
						<div>
							<p class="mb-0.5 text-xs text-gray-400 dark:text-gray-500">Last updated</p>
							<p class="font-mono text-xs text-gray-600 dark:text-gray-300">{workflow.updatedAt.toLocaleString()}</p>
						</div>
					</div>
				{/if}
			</div>
		{/if}
	</div>

	<p class="mt-2 text-right text-xs text-gray-400 dark:text-gray-600">
		Click any node to view details
	</p>
</div>

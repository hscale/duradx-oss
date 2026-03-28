import type { ValidationIssue, ChatNode, ChatEdge, ChatFlowMeta, SendMessageConfig, AskQuestionConfig, AskButtonsConfig, AIReplyConfig, ApiCallConfig, IntentMatchConfig, ConditionConfig, SetVariableConfig } from '../types';

export function validateFlow(nodes: ChatNode[], edges: ChatEdge[], flow: ChatFlowMeta): ValidationIssue[] {
	const issues: ValidationIssue[] = [];
	if (!flow.name.trim()) issues.push({ id: 'flow_name', severity: 'error', message: 'Chatbot name is required' });
	if (nodes.length === 0) { issues.push({ id: 'flow_empty', severity: 'warning', message: 'Flow has no nodes' }); return issues; }

	const targets = new Set(edges.map((e) => e.target));
	const sources = new Set(edges.map((e) => e.source));
	for (const n of nodes) {
		if (!sources.has(n.id) && !targets.has(n.id) && nodes.length > 1)
			issues.push({ id: `orphan_${n.id}`, nodeId: n.id, severity: 'warning', message: `"${n.label}" is not connected` });
	}

	for (const n of nodes) {
		if (!n.label.trim()) issues.push({ id: `label_${n.id}`, nodeId: n.id, severity: 'error', message: 'Label is required', field: 'label' });
		switch (n.type) {
			case 'sendMessage': { const c = n.config as SendMessageConfig; if (!c.text?.trim()) issues.push({ id: `msg_${n.id}`, nodeId: n.id, severity: 'error', message: 'Message text is required', field: 'text' }); break; }
			case 'askQuestion': { const c = n.config as AskQuestionConfig; if (!c.prompt?.trim()) issues.push({ id: `q_${n.id}`, nodeId: n.id, severity: 'error', message: 'Question prompt is required', field: 'prompt' }); if (!c.variableName?.trim()) issues.push({ id: `qv_${n.id}`, nodeId: n.id, severity: 'error', message: 'Variable name is required', field: 'variableName' }); break; }
			case 'askButtons': { const c = n.config as AskButtonsConfig; if (!c.prompt?.trim()) issues.push({ id: `bp_${n.id}`, nodeId: n.id, severity: 'error', message: 'Button prompt is required', field: 'prompt' }); if (!c.buttons?.length) issues.push({ id: `bb_${n.id}`, nodeId: n.id, severity: 'error', message: 'At least one button is required', field: 'buttons' }); break; }
			case 'condition': { const c = n.config as ConditionConfig; if (!c.expression?.trim()) issues.push({ id: `cond_${n.id}`, nodeId: n.id, severity: 'error', message: 'Expression is required', field: 'expression' }); break; }
			case 'intentMatch': { const c = n.config as IntentMatchConfig; if (!c.intents?.length) issues.push({ id: `int_${n.id}`, nodeId: n.id, severity: 'error', message: 'At least one intent is required', field: 'intents' }); break; }
			case 'setVariable': { const c = n.config as SetVariableConfig; if (!c.variableName?.trim()) issues.push({ id: `sv_${n.id}`, nodeId: n.id, severity: 'error', message: 'Variable name is required', field: 'variableName' }); break; }
			case 'aiReply': { const c = n.config as AIReplyConfig; if (!c.systemPrompt?.trim()) issues.push({ id: `ai_${n.id}`, nodeId: n.id, severity: 'error', message: 'System prompt is required', field: 'systemPrompt' }); break; }
			case 'apiCall': { const c = n.config as ApiCallConfig; if (!c.url?.trim()) issues.push({ id: `api_${n.id}`, nodeId: n.id, severity: 'error', message: 'URL is required', field: 'url' }); break; }
		}
	}
	return issues;
}

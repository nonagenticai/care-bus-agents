/**
 * The operator console and the demo-data page. Filled by the admin-i18n extraction slices.
 */
export const enConsole = {
	// Console page: tabs and chat header
	'console.tabs.label': 'Console view',
	'console.tab.chat': 'Chat',
	'console.tab.activity': 'Activity',
	'console.tab.details': 'Details',
	'console.chat.aria': 'Customer chat',
	'console.chat.kicker': 'Customer care · live',
	'console.chat.title': 'Care Bus Console',
	'console.chat.sub_demo':
		'Chat as the demo customer. Every message the agents exchange appears on the buses to the right. Live feed:',
	'console.chat.sub_customer':
		'Chat as a customer. Every message the agents exchange appears on the buses to the right. Live feed:',
	'console.chat.demo_tag': 'demo customer',
	'console.chat.agent_name': 'Interaction agent',
	'console.chat.case_published': '{case_id} published to customer-bus',
	'console.feed.connecting': 'connecting…',
	'console.feed.open': 'connected',
	'console.feed.retrying': 'reconnecting…',
	'console.feed.stopped': 'not connected',

	// Console page: outbox bubbles and chat notices
	'console.outbox.queued': 'queued',
	'console.outbox.sending': 'sending',
	'console.outbox.unknown': 'outcome unknown',
	'console.outbox.failed': 'not sent',
	'console.chat.holding':
		'The interaction agent is holding this request until it has every required field; nothing is on the bus yet.',
	'console.chat.typing': 'Interaction agent is replying…',
	'console.chat.unknown_outcome':
		'Send outcome unknown: the connection failed before the server answered, so it may or may not have received your message. New messages are paused until you settle this.',
	'console.chat.reload_conversation': 'Reload conversation',
	'console.chat.resend_anyway': 'Resend anyway',
	'console.chat.discard': 'Discard',
	'console.chat.retry_message': 'Retry message',
	'console.chat.not_sent': 'Not sent: {error}',
	'console.chat.rejected': 'the server rejected it before the page was reloaded.',
	'console.chat.unavailable': 'Conversation unavailable: {error}',
	'console.chat.start_conversation': 'Start conversation',
	'console.chat.placeholder': 'Type as the customer…',
	'console.chat.input_aria': 'Customer message',
	'console.chat.send': 'Send',
	'console.chat.new_conversation': 'New conversation',

	// Console page: demo controls
	'console.demo.controls': 'Demo controls',
	'console.demo.only': 'demo only',
	'console.demo.fault_intro':
		'Fault injection for demonstrations: it changes how the demo tools behave for everyone using this environment.',
	'console.demo.carrier_timeout': 'Next carrier call times out',
	'console.demo.carrier_timeout_set': 'The next carrier call will time out.',
	'console.needs_super_admin': 'Needs the super_admin role',

	// Console page: trace bar
	'console.trace.case': 'Case',
	'console.trace.filter_aria': 'Filter trace by case',
	'console.trace.all_cases': 'All cases ({count})',
	'console.trace.note':
		'Agent status is derived from the events seen here and consumer-group metrics, not reported by the agents.',
	'console.trace.trimmed_shown': {
		one: 'Showing the last {count} event per bus',
		other: 'Showing the last {count} events per bus',
	},
	// English elides the noun ("50 older not shown"), so its two forms read the same; a locale
	// whose adjective/noun inflects supplies its own forms. The count is still the family's key.
	// The " (" that opens the "(open the case …)" parenthetical ends this family, not the template,
	// so the whole sentence is catalog-composed and a unit test can guard it (e2e is local-only).
	'console.trace.trimmed_hidden': {
		one: '{count} older not shown (',
		other: '{count} older not shown (',
	},
	'console.trace.open_case': 'open the case',
	'console.trace.trimmed_tail': ' for its full trace).',

	// Console page: case activity panel
	'console.activity.aria': 'Case activity',
	'console.activity.kicker': 'Observed from bus events',
	'console.activity.case': 'Case',
	'console.activity.latest': 'latest seen',
	'console.activity.last_step': 'Last observed step',
	'console.activity.no_step': 'No events observed for this case yet.',
	'console.activity.outcome': 'Outcome',
	'console.activity.no_resolution': 'No resolution observed yet.',
	'console.activity.took': 'Took',
	'console.activity.elapsed': 'Elapsed',
	'console.activity.first_to_resolution': '{duration} (first to resolution event)',
	'console.activity.since_first': '{duration} since the first event',
	'console.activity.empty': 'No case on the bus yet. Activity appears once a request is fully qualified.',

	// Console page: bus lanes
	'console.bus.customer.empty':
		'Nothing yet. A request appears here only once the interaction agent has every required field, and its resolution comes back here.',
	'console.bus.worker.empty':
		'Work requests from the orchestrator go down; success or failure comes back up.',
	'console.bus.tool.empty':
		'MCP tool calls go down to the bridge; tool responses come back up to the worker.',
	'console.bus.dead.empty': 'No dead letters.',
	'console.bus.pending': 'pending',
	'console.bus.acked': 'acked',
	'console.bus.no_events': 'No events for case {caseId} in this lane.',
	'console.bus.new_event': { one: '{count} new event ↓', other: '{count} new events ↓' },
	'console.bus.ack_acked_title': 'XACKed by {group}',
	'console.bus.ack_pending_title': 'In {group}: not acknowledged yet',
	'console.direction.forward': 'forward',
	'console.direction.return_path': 'return path',

	// Inspector
	'console.inspector.aria': 'Inspector',
	'console.inspector.stream_on': 'Stream entry on {lane}-bus',
	'console.inspector.agent_kicker': 'Agent state · inferred from bus events and /api/agents',
	'console.inspector.stream_entry': 'Stream entry',
	'console.inspector.pick': 'Pick a message or an agent',
	'console.inspector.view_aria': 'Inspector view',
	'console.inspector.tab.summary': 'Summary',
	'console.inspector.tab.payload': 'Payload',
	'console.inspector.tab.raw': 'Raw',
	'console.inspector.no_summary': 'No plain-language summary for this topic.',
	'console.inspector.no_consumer': 'no consumer group',
	'console.inspector.no_links': 'This event names no case, tool or procedure.',
	'console.inspector.payload_heading': 'payload',
	'console.inspector.xadd': 'XADD {stream}',
	'console.inspector.envelope_heading': 'field "envelope" (Envelope JSON)',
	'console.inspector.status': 'Status:',
	'console.inspector.event_derived':
		'Event-derived: working and waiting are inferred from unanswered events seen in this conversation, not reported by the agent.',
	'console.inspector.runtime_heading': 'runtime · /api/agents',
	'console.inspector.no_runtime': '/api/agents has not answered; runtime state is unknown.',
	'console.inspector.outstanding_work': 'outstanding-work',
	'console.inspector.finished_work': 'finished-work',
	'console.inspector.none': 'None in this conversation.',
	'console.inspector.work_outstanding': 'outstanding',
	'console.inspector.work_succeeded': 'succeeded',
	'console.inspector.work_failed': 'failed',
	'console.inspector.empty_hint':
		'Click any message to see its stream entry and envelope, or an agent to see its work.',

	// Agent strip
	'console.agents.aria': 'Agents',
	'console.agents.front': 'Front',
	'console.agents.coordination': 'Coordination',
	'console.agents.workers': 'Worker agents · one per tool',
	'console.agents.bridge': 'MCP bridge',
	'console.agent.working': 'working',
	'console.agent.waiting': 'waiting',
	'console.agent.holding': 'holding',
	'console.agent.ready': 'ready',
	'console.agent.backlog': 'backlog',
	'console.agent.offline': 'offline',
	'console.agent.unknown': 'unknown',

	// Demo-data page
	'console.demo.title': 'Demo data',
	'console.demo.page_intro':
		'Fake CRM, order, carrier and payment data served by demo-backends. Change it here to stage a demo.',
	'console.demo.banner_title': 'This is demo data',
	'console.demo.banner_body':
		'Every record on these pages is demo data stored by demo-backends. Resetting restores its standard data set.',
	'console.demo.scenarios.title': 'Scenarios',
	'console.demo.scenarios.sub':
		'Each scenario changes records so the next conversation shows a specific path',
	'console.demo.run': 'Run…',
	'console.demo.confirm_aria': 'Confirm {name}',
	'console.demo.confirm_run': 'Changes demo records. Run it?',
	'console.demo.yes_run': 'Yes, run',
	'console.demo.scenario_done': 'Scenario {name} is set up.',
	'console.demo.no_scenarios': 'No scenarios defined.',
	'console.demo.fault.title': 'Fault injection',
	'console.demo.fault.sub': 'Make the next tool calls fail so retries and dead letters can be shown',
	'console.demo.tool': 'Tool',
	'console.demo.mode': 'Mode',
	'console.demo.mode_none': 'none (clear)',
	'console.demo.mode_timeout': 'timeout',
	'console.demo.mode_error': 'error',
	'console.demo.count': 'Count',
	'console.demo.apply': 'Apply',
	'console.demo.fault_cleared': 'Cleared faults for {tool}.',
	'console.demo.fault_armed': {
		one: 'Next {count} {tool} call: {mode}.',
		other: 'Next {count} {tool} calls: {mode}.',
	},
	// English "left" is invariant, so both forms read the same; es/fr/he inflect the participle and
	// a remaining count of 1 is reachable, so the count is the family's key.
	'console.demo.armed_left': {
		one: '{mode} × {count} left',
		other: '{mode} × {count} left',
	},
	'console.demo.no_faults': 'No faults armed.',
	'console.demo.reset.title': 'Reset all demo data',
	'console.demo.seed': 'Seed',
	'console.demo.reset_button': 'Reset…',
	'console.demo.reset_confirm': 'Cases in flight will end as failed. Reset now?',
	'console.demo.yes_reset': 'Yes, reset',
	'console.demo.reset_done': 'Demo data reset with seed {seed}.',

	// Agent catalogue names (console/bus.ts CATALOGUE) and the interaction agent's holding line.
	'console.agent.name.interaction': 'Interaction agent',
	'console.agent.name.orchestrator': 'Orchestrator agent',
	'console.agent.name.worker_crm': 'crm worker',
	'console.agent.name.worker_order': 'order worker',
	'console.agent.name.worker_delivery': 'delivery worker',
	'console.agent.name.worker_faq': 'faq worker',
	'console.agent.name.worker_business_rules': 'business-rules worker',
	'console.agent.name.worker_procedures': 'procedures worker',
	'console.agent.name.tool_executor': 'Tool executor (MCP bridge)',
	'console.agent.holding_line': 'asked the customer for more detail',
} as const;

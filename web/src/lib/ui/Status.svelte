<script lang="ts" module>
	import type { StringKey } from '$lib/i18n/messages';

	// ui.js statusOf plus open (warn) and unavailable (err).
	const MAP: Record<string, 'ok' | 'warn' | 'err' | 'muted'> = {
		ok: 'ok',
		healthy: 'ok',
		stable: 'ok',
		completed: 'ok',
		success: 'ok',
		PUBLISHED: 'ok',
		warn: 'warn',
		beta: 'warn',
		not_eligible: 'warn',
		degraded: 'warn',
		CANARY: 'warn',
		open: 'warn',
		running: 'warn',
		unsupported: 'err',
		queued: 'muted',
		rejected: 'err',
		cancelled: 'muted',
		cancelling: 'warn',
		deleting: 'warn',
		err: 'err',
		failed: 'err',
		failure: 'err',
		down: 'err',
		DISCARDED: 'err',
		unavailable: 'err',
		draft: 'muted',
		deprecated: 'muted',
		idle: 'muted',
		DRAFT: 'muted',
		ARCHIVED: 'muted',
	};
	// Case-insensitive: 'PUBLISHED', 'Published' and 'published' are the same status.
	const LOWER = Object.fromEntries(Object.entries(MAP).map(([k, v]) => [k.toLowerCase(), v]));
	export const statusOf = (w: string) => MAP[w] ?? LOWER[String(w ?? '').toLowerCase()] ?? 'muted';
	// The display text of every known status word; an unknown word shows raw (underscores as spaces).
	const LABELS = new Map<string, StringKey>([
		['ok', 'status.ok'],
		['healthy', 'status.healthy'],
		['stable', 'status.stable'],
		['completed', 'status.completed'],
		['success', 'status.success'],
		['PUBLISHED', 'status.PUBLISHED'],
		['warn', 'status.warn'],
		['beta', 'status.beta'],
		['not_eligible', 'status.not_eligible'],
		['degraded', 'status.degraded'],
		['CANARY', 'status.CANARY'],
		['open', 'status.open'],
		['running', 'status.running'],
		['unsupported', 'status.unsupported'],
		['queued', 'status.queued'],
		['rejected', 'status.rejected'],
		['cancelled', 'status.cancelled'],
		['cancelling', 'status.cancelling'],
		['deleting', 'status.deleting'],
		['err', 'status.err'],
		['failed', 'status.failed'],
		['failure', 'status.failure'],
		['down', 'status.down'],
		['DISCARDED', 'status.DISCARDED'],
		['unavailable', 'status.unavailable'],
		['draft', 'status.draft'],
		['deprecated', 'status.deprecated'],
		['idle', 'status.idle'],
		['DRAFT', 'status.DRAFT'],
		['ARCHIVED', 'status.ARCHIVED'],
	]);
</script>

<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';

	let { word, label }: { word: string; label?: string } = $props();
	const key = $derived(LABELS.get(word));
	const text = $derived(label ?? (key ? t(key) : word.replaceAll('_', ' ')));
</script>

<span class="st st-{statusOf(word)}" dir="auto"><i></i>{text}</span>

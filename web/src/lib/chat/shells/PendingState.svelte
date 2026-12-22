<script lang="ts">
	import { t, type ChatKey, type ChatLanguage } from '../messages';
	import type { LineStatus } from '../looks';
	import { unsent } from './types';

	/** The outbox status word ("sending", "queued", "outcome unknown", "not sent") while a send is unsettled. */
	let { status, lang, cls }: { status: LineStatus; lang: ChatLanguage; cls?: string } = $props();
</script>

{#if unsent(status)}<span class={cls}>{t(lang, ('pending_' + status) as ChatKey)}</span>{/if}

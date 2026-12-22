<script lang="ts">
	import { ICON } from '../icons';
	import { t, type ChatLanguage } from '../messages';

	/** The composer's submit button; disabled while locked or with no text to send. */
	let { locked, text, lang, cls }: { locked: boolean; text: string; lang: ChatLanguage; cls?: string } =
		$props();
</script>

<button class={cls} type="submit" disabled={locked || !text.trim()} aria-label={t(lang, 'shell_send_aria')}>
	<svg viewBox="0 0 24 24" aria-hidden="true"><path d={ICON.send} /></svg>
</button>

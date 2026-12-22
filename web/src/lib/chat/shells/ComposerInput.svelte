<script lang="ts">
	import { t, type ChatKey, type ChatLanguage } from '../messages';
	import { enterSends } from './types';

	/** The composer's textarea: Enter sends (unless Shift/IME), the placeholder follows the look. */
	let {
		text = $bindable(),
		lang,
		onsend,
		placeholderKey = 'shell_compose',
	}: { text: string; lang: ChatLanguage; onsend: () => void; placeholderKey?: ChatKey } = $props();
</script>

<textarea
	bind:value={text}
	rows="1"
	dir="auto"
	placeholder={t(lang, placeholderKey)}
	aria-label={t(lang, 'shell_message_aria')}
	onkeydown={(e) => enterSends(e, onsend)}></textarea>

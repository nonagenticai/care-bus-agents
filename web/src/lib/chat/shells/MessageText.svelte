<script lang="ts">
	/** Message direction follows the first strong character of the text. */
	const TEXT_DIR = 'auto';
	/** A message body; `cls` carries the look's text class (sk-text / wa-txt in shell.css). */
	let { text, cls }: { text: string; cls: string } = $props();
</script>

<div class={cls} dir={TEXT_DIR}>{text}</div>

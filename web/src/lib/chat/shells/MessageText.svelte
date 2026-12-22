<script lang="ts">
	/** A message body; `cls` carries the look's text class (sk-text / wa-txt in shell.css). */
	let { text, cls }: { text: string; cls: string } = $props();
</script>

<div class={cls} dir="auto">{text}</div>

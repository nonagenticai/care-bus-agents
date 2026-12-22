<script lang="ts">
	/** A system line in the transcript (e.g. "conversation started"). */
	let props: { text: string; cls?: string } = $props();
</script>

<div class={props.cls} data-testid="chat-message" data-role="system" dir="auto">{props.text}</div>

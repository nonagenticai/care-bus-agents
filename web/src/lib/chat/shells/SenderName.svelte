<script lang="ts">
	/** The speaker's display name in a message header. */
	let {
		you,
		customerName,
		agentName,
		cls,
	}: { you: boolean; customerName: string; agentName: string; cls?: string } = $props();
</script>

<span class={cls}>{you ? customerName : agentName}</span>

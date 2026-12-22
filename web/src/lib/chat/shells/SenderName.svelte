<script lang="ts">
	/** The speaker's display name in a message header. */
	let {
		you,
		customerName,
		agentName,
		cls,
		dir,
	}: {
		you: boolean;
		customerName: string;
		agentName: string;
		cls?: string;
		dir?: 'auto' | 'ltr' | 'rtl';
	} = $props();
</script>

<span class={cls} {dir}>{you ? customerName : agentName}</span>

<script lang="ts">
	/** The three-dot typing bubble inside a message row; the look's classes carry the animation. */
	let { cls }: { cls?: string } = $props();
</script>

<div class={cls} aria-hidden="true"><i></i><i></i><i></i></div>

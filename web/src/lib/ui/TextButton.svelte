<script lang="ts">
	/** A text-labelled button; `cls` carries the style variant (.btn by default) and `type` the form role. */
	let {
		label,
		onclick,
		cls = 'btn',
		type = 'button',
	}: { label: string; onclick: () => void; cls?: string; type?: 'button' | 'submit' } = $props();
</script>

<button class={cls} {type} {onclick}>{label}</button>

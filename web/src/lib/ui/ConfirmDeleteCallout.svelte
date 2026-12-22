<script lang="ts">
	import ConfirmDeleteActions from './ConfirmDeleteActions.svelte';

	let props: {
		ariaLabel: string;
		title: string;
		body: string;
		confirmLabel: string;
		onconfirm: () => void;
		oncancel: () => void;
	} = $props();
</script>

<div class="callout err" role="alertdialog" aria-label={props.ariaLabel}>
	<strong dir="auto">{props.title}</strong>
	<span>{props.body}</span>
	<ConfirmDeleteActions
		confirmLabel={props.confirmLabel}
		onconfirm={props.onconfirm}
		oncancel={props.oncancel}
	/>
</div>

<script lang="ts">
	import { initials } from '../looks';

	/** Decorative initials avatar; `cls` carries the look's base class and variant modifiers. */
	let { name, cls }: { name: string; cls?: string } = $props();
</script>

<div class={cls} aria-hidden="true">{initials(name)}</div>

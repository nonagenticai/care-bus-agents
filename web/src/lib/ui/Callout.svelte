<script lang="ts" module>
	// Per-kind glyph so the kind is not conveyed by colour alone.
	const ICON: Record<'gap' | 'info' | 'err', string> = { gap: 'warn', info: 'info', err: 'err' };
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	let {
		kind,
		title,
		role,
		dir,
		plain = false,
		children,
	}: {
		kind: 'gap' | 'info' | 'err';
		title: string;
		/** DOM role for inline alerts, e.g. alert. */
		role?: string;
		/** Writing direction of the message span, e.g. auto. */
		dir?: 'auto' | 'ltr' | 'rtl';
		/** Plain strong + span without the kind glyph/title class (matches legacy inline alerts). */
		plain?: boolean;
		children: Snippet;
	} = $props();
</script>

<div class="callout {kind}" {role}>
	{#if plain}
		<strong>{title}</strong><span {dir}>{@render children()}</span>
	{:else}
		<strong class="callout-title"><Icon name={ICON[kind]} size={16} />{title}</strong><span>
			{@render children()}
		</span>
	{/if}
</div>

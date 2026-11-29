<script lang="ts">
	import { LOOKS, saveLook, type Look } from './looks';
	import { t, type ChatKey, type ChatLanguage } from './messages';

	/** The chat look; every pick is kept for this viewer (localStorage). */
	let { look = $bindable(), lang = 'en' }: { look: Look; lang?: ChatLanguage } = $props();
	function pick(id: Look) {
		look = id;
		saveLook(id);
	}
</script>

<div class="seg" role="group" aria-label={t(lang, 'look_aria')}>
	{#each LOOKS as [id] (id)}
		<button
			type="button"
			class="tab"
			class:on={id === look}
			aria-pressed={id === look}
			onclick={() => pick(id)}
		>
			{t(lang, ('look_' + id) as ChatKey)}
		</button>
	{/each}
</div>

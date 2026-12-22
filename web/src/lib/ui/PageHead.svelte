<script lang="ts">
	let { title, sub, subDir }: { title: string; sub: string; subDir?: 'auto' | 'ltr' | 'rtl' } = $props();
</script>

<header class="page-head">
	<div>
		<h1>{title}</h1>
		<p dir={subDir}>{sub}</p>
	</div>
</header>

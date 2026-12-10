<script lang="ts">
	import { pageTitle, SITE_TITLE } from '#lib/title.ts';
</script>

<svelte:head>
	<title>{pageTitle()}</title>
</svelte:head>

<main class="hero min-h-screen bg-base-200">
	<div class="hero-content text-center">
		<div class="max-w-md">
			<h1 class="text-5xl font-bold">{SITE_TITLE}</h1>
			<p class="py-6">Will your snow melt before you need to shovel? Coming soon.</p>
			<button class="btn btn-primary">Get started</button>
		</div>
	</div>
</main>

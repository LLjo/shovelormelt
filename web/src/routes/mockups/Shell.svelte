<script lang="ts">
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import { SITUATIONS, type Situation } from './mock.ts';

	let {
		name,
		children
	}: {
		/** "A · One answer" */
		name: string;
		children: Snippet<[Situation]>;
	} = $props();

	let current = $state<Situation>(SITUATIONS[0]!);

	// `#melts` etc. picks the situation, so a link or a screenshot can point at one.
	function fromHash() {
		const id = location.hash.slice(1);
		current = SITUATIONS.find((s) => s.id === id) ?? SITUATIONS[0]!;
	}

	onMount(() => {
		fromHash();
		addEventListener('hashchange', fromHash);
		return () => removeEventListener('hashchange', fromHash);
	});
</script>

<svelte:head>
	<title>Mockup {name} · Shovel or Melt</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<div class="min-h-screen bg-base-200">
	<div class="border-b border-base-300 bg-base-100 px-4 py-2 text-sm">
		<div class="mx-auto flex max-w-5xl flex-wrap items-center gap-x-3 gap-y-2">
			<a class="link font-semibold" href={resolve('/mockups')}>Mockups</a>
			<span class="badge badge-neutral">{name}</span>
			<nav aria-label="Example situation" class="flex flex-wrap gap-1">
				{#each SITUATIONS as s (s.id)}
					<a
						class="btn btn-xs {current.id === s.id ? 'btn-primary' : 'btn-ghost'}"
						href="#{s.id}"
						aria-current={current.id === s.id ? 'true' : undefined}
					>
						{s.label}
					</a>
				{/each}
			</nav>
		</div>
	</div>

	<div class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-6 lg:max-w-5xl">
		<header class="flex items-center justify-between gap-2">
			<div>
				<p class="text-xl font-bold">Shovel or Melt</p>
				<p class="text-sm text-base-content/80">Bollnäs · updated 10:12</p>
			</div>
			<ThemeToggle />
		</header>
		<main>
			{@render children(current)}
		</main>
	</div>
</div>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import { AREA_DEFAULT, AREA_KEY, clampArea, SITUATIONS, type Situation } from './v2.ts';

	let {
		name,
		children
	}: {
		/** "A · Graph first" */
		name: string;
		children: Snippet<[Situation, number, (m2: number) => void]>;
	} = $props();

	let current = $state<Situation>(SITUATIONS[0]!);
	let area = $state(AREA_DEFAULT);

	// `#melts` etc. picks the situation, so a link or a screenshot can point at one.
	function fromHash() {
		const id = location.hash.slice(1);
		current = SITUATIONS.find((s) => s.id === id) ?? SITUATIONS[0]!;
	}

	/** The driveway size, remembered as the real page would. */
	function setArea(m2: number) {
		if (!Number.isFinite(m2)) return;
		area = clampArea(m2);
		try {
			localStorage.setItem(AREA_KEY, String(area));
		} catch {
			// Storage blocked: the size lasts for this page only.
		}
	}

	onMount(() => {
		fromHash();
		try {
			const saved = Number(localStorage.getItem(AREA_KEY));
			if (saved > 0) area = clampArea(saved);
		} catch {
			// Storage blocked: keep the default.
		}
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
		<div class="mx-auto flex max-w-6xl flex-wrap items-center gap-x-3 gap-y-2">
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

	<div class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-4 lg:max-w-6xl">
		<header class="flex items-center justify-between gap-2">
			<div class="flex items-baseline gap-2">
				<p class="text-lg font-bold">Shovel or Melt</p>
				<button type="button" class="link text-sm text-base-content/80">Bollnäs</button>
			</div>
			<ThemeToggle />
		</header>
		<main>
			{@render children(current, area, setArea)}
		</main>
	</div>
</div>

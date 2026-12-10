<script lang="ts">
	import { resolve } from '$app/paths';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import { SITUATIONS } from './mock.ts';

	const OPTIONS = [
		{
			href: resolve('/mockups/a'),
			name: 'A · One answer',
			idea: 'Only the answer, when, and one line of why, big and centred on a calm page. A small coloured icon hints at the mood. Everything else, chart included, sits behind one "Details".',
			tradeoff:
				'The calmest and clearest. But the why rests on one sentence, and the chart is out of sight until you open Details.'
		},
		{
			href: resolve('/mockups/b'),
			name: 'B · Timeline',
			idea: 'The answer, then the next day as 4 plain steps: "snow stops at 14:00", "shovel once, 20 min", "freezes tonight". Your step is highlighted. Down the page on a phone, across it on a wide screen.',
			tradeoff:
				'Explains the why better than any line of text, and replaces "The plan" and the chart up front. But it is more to read, and the engine would need to produce these steps.'
		},
		{
			href: resolve('/mockups/c'),
			name: 'C · Traffic light',
			idea: 'A coloured card with a lit lamp: green = leave it, amber = not yet, red = shovel now. Three facts stay visible under it (on the ground, coming, how sure).',
			tradeoff:
				'Read at a glance, even from across the room. But three colours flatten the nuance ("shovel twice" and "after 14:00" are both amber), and it is the loudest of the three.'
		}
	];
</script>

<svelte:head>
	<title>Verdict page mockups · Shovel or Melt</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<div class="min-h-screen bg-base-200">
	<main class="mx-auto flex max-w-3xl flex-col gap-6 px-4 py-8">
		<header class="flex items-start justify-between gap-2">
			<div class="space-y-1">
				<h1 class="text-3xl font-bold">Verdict page: 3 mockups</h1>
				<p class="text-base-content/80">
					Pick one. Each has the same {SITUATIONS.length} example situations; switch between them in the
					bar at the top. Mock data only.
				</p>
			</div>
			<ThemeToggle />
		</header>

		<ul class="grid gap-4">
			{#each OPTIONS as o (o.href)}
				<li class="card bg-base-100 shadow-sm">
					<div class="card-body gap-2">
						<h2 class="card-title">
							<a class="link" href={o.href}>{o.name}</a>
						</h2>
						<p><span class="font-semibold">Idea:</span> {o.idea}</p>
						<p><span class="font-semibold">Trade-off:</span> {o.tradeoff}</p>
					</div>
				</li>
			{/each}
		</ul>

		<p class="text-sm text-base-content/80">
			All three share the same Details: the plan, other options, how sure, the numbers, a depth
			chart and "I've shoveled". Situations:
			{SITUATIONS.map((s) => s.label).join(', ')}.
		</p>
	</main>
</div>

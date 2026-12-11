<script lang="ts">
	import { resolve } from '$app/paths';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import { SITUATIONS } from './v2.ts';

	const OPTIONS = [
		{
			href: resolve('/mockups/v2-a'),
			name: 'A · Graph first',
			idea: 'A short answer, then one big chart. The chart says when to shovel and how long, right where it happens, with day and night shaded. The driveway size is a tap on "50 m²" under it.',
			tradeoff:
				'The least text, and the chart replaces the timeline. But the chart has to carry the story, and the size setting is easy to miss.'
		},
		{
			href: resolve('/mockups/v2-b'),
			name: 'B · Four boxes',
			idea: 'The answer, then four boxes: Now → Today → Tonight → Tomorrow, a few words each. Your jobs are coloured and show the minutes. A plainer chart under them, then a slider for the driveway size.',
			tradeoff:
				'Easiest to follow without reading a chart. But it says things twice (boxes and chart), and it is the longest page.'
		},
		{
			href: resolve('/mockups/v2-c'),
			name: 'C · One word',
			idea: 'A coloured card with one word ("Shovel", "Leave it") and two big numbers: when, and how long. The big chart sits beside it on a wide screen. The size is a question with "1 car / 2 cars / Big".',
			tradeoff:
				'Read at a glance, and car sizes beat square metres. But one word loses some nuance, and on a phone the chart is further down.'
		}
	];
</script>

<svelte:head>
	<title>Front page mockups · Shovel or Melt</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<div class="min-h-screen bg-base-200">
	<main class="mx-auto flex max-w-3xl flex-col gap-6 px-4 py-8">
		<header class="flex items-start justify-between gap-2">
			<div class="space-y-1">
				<h1 class="text-3xl font-bold">Front page: 3 mockups</h1>
				<p class="text-base-content/80">
					Pick one. Each has the same {SITUATIONS.length} example situations; switch them in the bar at
					the top. Try the driveway size too: the minutes change, and on "Shovel twice" a small driveway
					(under 30 m²) gets one go instead. Mock data only.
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
			All three: "It's shoveled" under the answer, the chart with now and the shovel times on it,
			the size remembered on this device, and a small "More" with the numbers. Situations:
			{SITUATIONS.map((s) => s.label).join(', ')}.
		</p>
	</main>
</div>

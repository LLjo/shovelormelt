<script lang="ts">
	import DepthStrip from './DepthStrip.svelte';
	import type { Situation } from './mock.ts';

	let {
		s,
		chart = true,
		plan = true
	}: { s: Situation; chart?: boolean; plan?: boolean } = $props();

	let shoveled = $state(false);
</script>

<!-- What every option keeps behind "Details": the plan, other options, how sure, numbers, chart. -->
<div class="space-y-5 text-sm">
	{#if plan && s.plan.length > 0}
		<section>
			<h3 class="font-semibold">The plan</h3>
			<ol class="mt-1 space-y-1">
				{#each s.plan as p, i (i)}
					<li>
						<span class="font-semibold">{p.at}</span>
						<span class="text-base-content/80">
							· {p.depthCm} cm of {p.snow} · about {p.minutes} min with a {p.tool}
						</span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}

	<section>
		<h3 class="font-semibold">Other options</h3>
		<ul class="mt-1 space-y-1 text-base-content/80">
			{#each s.otherOptions as o, i (i)}
				<li>{o.text}: {o.cost}</li>
			{/each}
		</ul>
	</section>

	<section>
		<h3 class="font-semibold">How sure</h3>
		<p class="mt-1 text-base-content/80">
			{s.sure}. Based on 50 forecast runs for your spot.
		</p>
	</section>

	<dl class="grid grid-cols-3 gap-2">
		<div class="rounded-box bg-base-200 p-2">
			<dt class="text-xs text-base-content/80">On the ground</dt>
			<dd class="text-lg font-bold">{s.onGroundCm} cm</dd>
			<dd class="text-xs text-base-content/80">{s.condition}</dd>
		</div>
		<div class="rounded-box bg-base-200 p-2">
			<dt class="text-xs text-base-content/80">New snow, 24 h</dt>
			<dd class="text-lg font-bold">{s.newSnow24hCm} cm</dd>
		</div>
		<div class="rounded-box bg-base-200 p-2">
			<dt class="text-xs text-base-content/80">{s.meltBy ? 'Melted by' : 'Shovelling'}</dt>
			<dd class="text-lg font-bold">
				{s.meltBy ?? (s.plan.length ? `${s.plan.reduce((t, p) => t + p.minutes, 0)} min` : 'None')}
			</dd>
		</div>
	</dl>

	{#if chart}
		<DepthStrip {s} />
	{/if}

	<div class="flex flex-wrap items-center gap-2">
		{#if shoveled}
			<p class="font-semibold">Cleared at 10:12. Counting only new snow.</p>
			<button type="button" class="link" onclick={() => (shoveled = false)}>Undo</button>
		{:else}
			<button type="button" class="btn btn-sm" onclick={() => (shoveled = true)}>
				I've shoveled
			</button>
			<button type="button" class="btn btn-ghost btn-sm">Earlier…</button>
		{/if}
	</div>
	<p class="text-xs text-base-content/80">Times are local. Minutes are for a 50 m² driveway.</p>
</div>

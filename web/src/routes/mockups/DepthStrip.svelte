<script lang="ts">
	import type { Situation } from './mock.ts';

	let { s }: { s: Situation } = $props();

	const max = $derived(Math.max(5, ...s.depth.map((d) => d.cm)));
	const summary = $derived(
		`Snow depth over the next 24 hours: ${s.depth.map((d) => `${d.time} ${d.cm} cm`).join(', ')}.`
	);
</script>

<!-- A stand-in for the depth chart: bars every 3 h, striped while it snows, a dot where you shovel. -->
<figure class="space-y-1">
	<div class="flex h-28 items-end gap-1" role="img" aria-label={summary}>
		{#each s.depth as d, i (i)}
			<div class="flex h-full flex-1 flex-col items-center justify-end gap-1">
				{#if d.shovel}
					<span class="size-2 rounded-full bg-primary" aria-hidden="true"></span>
				{/if}
				<div
					class="w-full rounded-t {d.snowing
						? 'bg-[repeating-linear-gradient(135deg,var(--condition-wet)_0_4px,var(--condition-powder)_4px_8px)]'
						: 'bg-(--condition-slush)'}"
					style:height="{Math.max(4, (d.cm / max) * 100)}%"
				></div>
			</div>
		{/each}
	</div>
	<div class="flex gap-1 text-xs text-base-content/80" aria-hidden="true">
		{#each s.depth as d, i (i)}
			<span class="flex-1 text-center">{d.time}</span>
		{/each}
	</div>
	<figcaption class="text-xs text-base-content/80">
		Snow on the ground, next 24 h. Striped: snowing. Dot: shovel.
	</figcaption>
</figure>

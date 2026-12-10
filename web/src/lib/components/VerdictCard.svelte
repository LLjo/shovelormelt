<script lang="ts">
	import type { Verdict, VerdictKind } from '#lib/api.ts';
	import { confidence, dayClock, formatCm, headline } from '#lib/format.ts';

	let { verdict }: { verdict: Verdict } = $props();

	// Literal class strings so Tailwind picks them up.
	const COLORS: Record<VerdictKind, string> = {
		shovel: 'bg-warning text-warning-content',
		melt_tonight: 'bg-success text-success-content',
		melt_soon: 'bg-info text-info-content',
		no_snow: 'bg-base-300 text-base-content'
	};

	const head = $derived(headline(verdict));
	const conf = $derived(confidence(verdict.confidence));
	const meltClock = $derived(verdict.melt_by === null ? '' : dayClock(verdict.melt_by));
</script>

<article class="space-y-2">
	<div class="card shadow {COLORS[verdict.verdict]}">
		<div class="card-body gap-3 p-6">
			<h2 class="text-4xl font-black sm:text-5xl">{head.title}</h2>
			{#if head.when}
				<p class="text-lg font-semibold">Below 1 cm by {head.when}</p>
			{/if}
			<p class="text-base">{verdict.reason}</p>
			<div>
				<span class="badge badge-outline">{conf.label} · {conf.percent}%</span>
			</div>
		</div>
	</div>

	<dl class="stats stats-vertical w-full bg-base-100 shadow sm:stats-horizontal">
		<div class="stat">
			<dt class="stat-title">On the ground</dt>
			<dd class="stat-value text-2xl">{formatCm(verdict.current_snow_cm)}</dd>
		</div>
		<div class="stat">
			<dt class="stat-title">New snow, next 24 h</dt>
			<dd class="stat-value text-2xl">{formatCm(verdict.new_snow_next_24h_cm)}</dd>
		</div>
		<div class="stat">
			<dt class="stat-title">Melts below 1 cm</dt>
			<dd class="stat-value text-2xl">{meltClock || '—'}</dd>
		</div>
	</dl>
	<p class="px-1 text-xs text-base-content/80">Times are local to the location.</p>
</article>

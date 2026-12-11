<script lang="ts">
	import type { Forecast, Load, Verdict } from '#lib/api.ts';
	import { planChart, PHONE_WINDOW_HOURS, WINDOW_HOURS } from '#lib/chart.ts';
	import EffortLine from '#lib/components/EffortLine.svelte';
	import PlanChart from '#lib/components/PlanChart.svelte';
	import PlanTable from '#lib/components/PlanTable.svelte';
	import Shoveled from '#lib/components/Shoveled.svelte';
	import { formatCm, formatWait, headline, howSure, workText } from '#lib/format.ts';
	import { why } from '#lib/why.ts';

	let {
		verdict,
		forecast,
		offsetMinutes,
		area,
		retryIn,
		onarea,
		onretry,
		onshoveled,
		onundo,
		moreOpen = $bindable(false)
	}: {
		verdict: Verdict;
		/** The hourly projection: the chart, and the "why". */
		forecast: Load<Forecast>;
		/** The location's UTC offset: the time picker is in the location's time, like the rest. */
		offsetMinutes: number;
		/** The driveway in m²: the minutes are for this size. */
		area: number;
		/** Seconds until the forecast may be fetched again. */
		retryIn: number;
		/** The user set a new driveway size. */
		onarea: (m2: number) => void;
		onretry: () => void;
		/** The user cleared the snow at this time, in UTC milliseconds. */
		onshoveled: (utcMs: number) => void;
		onundo: () => void;
		/** More stays open while the verdict reloads, say after "It's shoveled". */
		moreOpen?: boolean;
	} = $props();

	// A short answer, one "why", the chart, how much work; the rest is behind More.
	let width = $state(1280);
	const hours = $derived(forecast.status === 'ready' ? forecast.data.hourly_projection : null);
	const head = $derived(headline(verdict));
	const reason = $derived(why(verdict, hours));
	const unsure = $derived(howSure(verdict.confidence) === 'Not sure yet');
	const chart = $derived(
		hours ? planChart(verdict, hours, width < 640 ? PHONE_WINDOW_HOURS : WINDOW_HOURS) : null
	);
</script>

<svelte:window bind:innerWidth={width} />

<article class="flex flex-col gap-4">
	<div class="space-y-1">
		<h2 class="text-4xl font-black text-balance sm:text-5xl">{head.title}</h2>
		{#if head.detail}
			<p class="text-xl font-semibold">{head.detail}</p>
		{/if}
		{#if reason}
			<p class="text-lg text-pretty text-base-content/80">{reason}</p>
		{/if}
		{#if unsure}
			<p class="text-base text-base-content/80">The forecast is unsure. Check again later.</p>
		{/if}
		<!-- Under the answer, small: the answer stays the first thing you see. -->
		<div class="pt-2">
			<Shoveled {verdict} {offsetMinutes} {onshoveled} {onundo} />
		</div>
	</div>

	<section class="card bg-base-100 shadow-sm" aria-label="Snow on your driveway">
		<div class="card-body gap-3 p-3 sm:p-6">
			{#if forecast.status === 'error'}
				<div class="flex h-56 flex-col items-center justify-center gap-3 sm:h-80">
					<p class="text-base-content/80">Chart unavailable right now.</p>
					<button type="button" class="btn btn-sm" disabled={retryIn > 0} onclick={onretry}>
						{retryIn > 0 ? `Try again in ${formatWait(retryIn)}` : 'Try again'}
					</button>
				</div>
			{:else if chart}
				<PlanChart {chart} />
			{:else if forecast.status === 'ready'}
				<p class="flex h-56 items-center justify-center text-base-content/80 sm:h-80">
					Chart unavailable right now.
				</p>
			{:else}
				<div class="skeleton h-56 w-full sm:h-80" aria-hidden="true"></div>
			{/if}

			<EffortLine text={workText(verdict)} {area} {onarea} />
		</div>
	</section>

	<details class="collapse-arrow collapse bg-base-100 shadow-sm" bind:open={moreOpen}>
		<summary class="collapse-title font-semibold">More</summary>
		<div class="collapse-content space-y-3 text-sm">
			<dl class="grid grid-cols-3 gap-2">
				<div class="rounded-box bg-base-200 p-2">
					<dt class="text-xs text-base-content/80">Snow now</dt>
					<dd class="text-lg font-bold">{formatCm(verdict.current_snow_cm)}</dd>
				</div>
				<div class="rounded-box bg-base-200 p-2">
					<dt class="text-xs text-base-content/80">New snow, 24 h</dt>
					<dd class="text-lg font-bold">{formatCm(verdict.new_snow_next_24h_cm)}</dd>
				</div>
				<div class="rounded-box bg-base-200 p-2">
					<dt class="text-xs text-base-content/80">How sure</dt>
					<dd class="text-lg font-bold">{howSure(verdict.confidence)}</dd>
				</div>
			</dl>
			{#if chart}
				<PlanTable {chart} />
			{/if}
			<p class="text-xs text-base-content/80">Times are local to the location.</p>
		</div>
	</details>
</article>

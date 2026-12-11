<script lang="ts">
	import type { Alternative, Forecast, Load, Verdict } from '#lib/api.ts';
	import DepthChart from '#lib/components/DepthChart.svelte';
	import Shoveled from '#lib/components/Shoveled.svelte';
	import Timeline from '#lib/components/Timeline.svelte';
	import {
		CONDITION_LABELS,
		confidence,
		dayClock,
		formatCm,
		formatEffort,
		headline,
		passTimes,
		plainReason,
		roughMinutes
	} from '#lib/format.ts';
	import { timeline } from '#lib/timeline.ts';

	let {
		verdict,
		forecast,
		offsetMinutes,
		retryIn,
		onretry,
		onshoveled,
		onundo,
		detailsOpen = $bindable(false)
	}: {
		verdict: Verdict;
		/** The hourly projection: a step of the timeline, and the chart. */
		forecast: Load<Forecast>;
		/** The location's UTC offset: the time picker is in the location's time, like the rest. */
		offsetMinutes: number;
		/** Seconds until the forecast may be fetched again. */
		retryIn: number;
		onretry: () => void;
		/** The user cleared the snow at this time, in UTC milliseconds. */
		onshoveled: (utcMs: number) => void;
		onundo: () => void;
		/** Details stays open while the verdict reloads, say after "It's shoveled". */
		detailsOpen?: boolean;
	} = $props();

	// The answer, one "why", then what happens; the rest is behind Details.
	const head = $derived(headline(verdict));
	const why = $derived(plainReason(verdict));
	const conf = $derived(confidence(verdict.confidence));
	const steps = $derived(
		timeline(verdict, forecast.status === 'ready' ? forecast.data.hourly_projection : null)
	);
	const effort = $derived(verdict.plan.reduce((sum, p) => sum + p.expected_effort, 0));
	const condition = $derived(
		verdict.snow_condition_now === null ? null : CONDITION_LABELS[verdict.snow_condition_now]
	);
	const third = $derived.by(() => {
		if (verdict.verdict === 'skip_it_melts') {
			return {
				title: 'Melted by',
				value: verdict.melt_by === null ? '—' : dayClock(verdict.melt_by)
			};
		}
		return { title: 'Shovelling', value: verdict.plan.length > 0 ? roughMinutes(effort) : 'None' };
	});

	/** An alternative's effort counts what is still there after 48 h; the plan's passes do not. */
	function option(a: Alternative): string {
		if (a.plan.length === 0) {
			return a.expected_effort > 0
				? `Leave it: ${formatEffort(a.expected_effort)} to clear it later`
				: 'Leave it: no shovelling';
		}
		return `Shovel ${passTimes(a.plan, verdict.generated_at)}: ${formatEffort(a.expected_effort)} in all`;
	}
</script>

<article class="flex flex-col gap-6">
	<div class="space-y-2">
		<h2 class="text-4xl font-black text-balance sm:text-5xl">{head.title}</h2>
		{#if head.detail}
			<p class="text-lg font-semibold">{head.detail}</p>
		{/if}
		{#if why}
			<p class="text-base text-pretty text-base-content/80">{why}</p>
		{/if}
		{#if conf.label === 'Low confidence'}
			<p class="text-sm text-base-content/80">
				The forecast is unsure about this. Check again later.
			</p>
		{/if}
		<!-- Under the answer, small: the answer stays the first thing you see. -->
		<div class="pt-2">
			<Shoveled {verdict} {offsetMinutes} {onshoveled} {onundo} />
		</div>
	</div>

	<section class="card bg-base-100 shadow-sm" aria-labelledby="steps-title">
		<div class="card-body gap-4 p-4 sm:p-6">
			<h3 id="steps-title" class="text-sm font-semibold text-base-content/80">What happens</h3>
			{#if forecast.status === 'loading'}
				<div class="skeleton h-48 w-full lg:h-20" aria-hidden="true"></div>
			{:else}
				<Timeline {steps} />
			{/if}
		</div>
	</section>

	<details class="collapse-arrow collapse bg-base-100 shadow-sm" bind:open={detailsOpen}>
		<summary class="collapse-title font-semibold">Details</summary>
		<div class="collapse-content space-y-5 text-sm">
			{#if verdict.plan.length > 0}
				<section>
					<h3 class="font-semibold">The plan</h3>
					<ol class="mt-1 space-y-1">
						{#each verdict.plan as pass, i (pass.at)}
							<li class="flex flex-wrap items-baseline gap-x-2">
								<!-- Numbered like the lines on the chart. -->
								<span class="badge shrink-0 badge-sm badge-neutral" aria-hidden="true">
									{i + 1}
								</span>
								<span class="font-semibold">{dayClock(pass.at)}</span>
								<span class="text-base-content/80">
									{formatCm(pass.depth_cm)} of {CONDITION_LABELS[pass.condition].toLowerCase()} ·
									{formatEffort(pass.expected_effort)}
								</span>
							</li>
						{/each}
					</ol>
				</section>
			{/if}

			{#if verdict.alternatives.length > 0}
				<section>
					<h3 class="font-semibold">Other options</h3>
					<ul class="mt-1 space-y-1 text-base-content/80">
						{#each verdict.alternatives as alternative, i (i)}
							<li>{option(alternative)}</li>
						{/each}
					</ul>
					<p class="mt-1 text-xs text-base-content/80">
						Their minutes include clearing what is still there after 48 h.
					</p>
				</section>
			{/if}

			<section>
				<h3 class="font-semibold">How sure</h3>
				<p class="mt-1 text-base-content/80">
					{conf.label} · {conf.percent}%. How well 13 slightly different versions of the forecast
					agree on this plan.
				</p>
			</section>

			<dl class="grid grid-cols-3 gap-2">
				<div class="rounded-box bg-base-200 p-2">
					<dt class="text-xs text-base-content/80">On the ground</dt>
					<dd class="text-lg font-bold">{formatCm(verdict.current_snow_cm)}</dd>
					{#if condition}
						<dd class="text-xs text-base-content/80">{condition}</dd>
					{/if}
				</div>
				<div class="rounded-box bg-base-200 p-2">
					<dt class="text-xs text-base-content/80">New snow, next 24 h</dt>
					<dd class="text-lg font-bold">{formatCm(verdict.new_snow_next_24h_cm)}</dd>
				</div>
				<div class="rounded-box bg-base-200 p-2">
					<dt class="text-xs text-base-content/80">{third.title}</dt>
					<dd class="text-lg font-bold">{third.value}</dd>
				</div>
			</dl>

			<DepthChart
				{forecast}
				meltBy={verdict.melt_by}
				nowCm={verdict.current_snow_cm}
				nowCondition={verdict.snow_condition_now}
				plan={verdict.plan}
				shoveledAt={verdict.shoveled_at}
				{retryIn}
				{onretry}
			/>

			<p class="text-xs text-base-content/80">
				Times are local to the location. Effort is rough minutes for a 50 m² driveway.
			</p>
		</div>
	</details>
</article>

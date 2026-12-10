<script lang="ts">
	import type { Forecast, Load } from '#lib/api.ts';
	import { depthChart } from '#lib/chart.ts';

	let {
		forecast,
		meltBy,
		nowCm,
		retryIn,
		onretry
	}: {
		forecast: Load<Forecast>;
		meltBy: string | null;
		/** The verdict's current depth; null while the verdict is still loading. */
		nowCm: number | null;
		retryIn: number;
		onretry: () => void;
	} = $props();

	const chart = $derived(
		forecast.status === 'ready' && nowCm !== null
			? depthChart(forecast.data.hourly_projection, meltBy, nowCm)
			: null
	);
</script>

<section class="card bg-base-100 shadow" aria-labelledby="depth-chart-title">
	<div class="card-body gap-3 p-4 sm:p-6">
		<h2 id="depth-chart-title" class="card-title text-lg">Snow depth, next 48 h</h2>
		{#if forecast.status === 'error'}
			<div class="flex h-48 flex-col items-center justify-center gap-3 sm:h-64">
				<p class="grow-0 text-base-content/80">Chart unavailable right now.</p>
				<button type="button" class="btn btn-sm" disabled={retryIn > 0} onclick={onretry}>
					{retryIn > 0 ? `Try again in ${retryIn} s` : 'Try again'}
				</button>
			</div>
		{:else if forecast.status !== 'ready' || nowCm === null}
			<div class="skeleton h-48 w-full sm:h-64" aria-hidden="true"></div>
		{:else if chart}
			<!-- DaisyUI styles `.card figure` as a centred flex box with overflow hidden; undo both. -->
			<figure class="m-0 block overflow-visible py-1">
				<div class="relative pl-10">
					<svg
						role="img"
						aria-label={chart.summary}
						viewBox="0 0 100 100"
						preserveAspectRatio="none"
						class="block h-40 w-full overflow-visible sm:h-56"
					>
						<g class="text-primary">
							<path d={chart.area} fill="currentColor" fill-opacity="0.15" />
							<path
								d={chart.line}
								fill="none"
								stroke="currentColor"
								stroke-width="2"
								stroke-linejoin="round"
								vector-effect="non-scaling-stroke"
							/>
						</g>
						<line
							class="text-base-content/50"
							x1="0"
							x2="100"
							y1={chart.thresholdY}
							y2={chart.thresholdY}
							stroke="currentColor"
							stroke-width="1"
							stroke-dasharray="4 4"
							vector-effect="non-scaling-stroke"
						/>
						<line
							class="text-base-content/30"
							x1="0"
							x2="100"
							y1="100"
							y2="100"
							stroke="currentColor"
							stroke-width="1"
							vector-effect="non-scaling-stroke"
						/>
						{#if chart.meltX !== null}
							<line
								class="text-success"
								x1={chart.meltX}
								x2={chart.meltX}
								y1="0"
								y2="100"
								stroke="currentColor"
								stroke-width="2"
								stroke-dasharray="4 4"
								vector-effect="non-scaling-stroke"
							/>
						{/if}
					</svg>
					<div aria-hidden="true" class="text-xs text-base-content/80">
						<span class="absolute top-0 left-0 -translate-y-1/2">{chart.max} cm</span>
						<span
							class="absolute left-0 -translate-y-1/2"
							style:top="{chart.thresholdY}%"
							class:hidden={chart.thresholdY < 8 || chart.thresholdY > 92}
						>
							1 cm
						</span>
						<span class="absolute bottom-0 left-0 translate-y-1/2">0</span>
					</div>
				</div>
				<div aria-hidden="true" class="relative mt-2 ml-10 h-4 text-xs text-base-content/80">
					{#each chart.ticks as t, i (i)}
						<span
							class="absolute whitespace-nowrap {t.primary ? '' : 'hidden sm:block'} {i === 0
								? ''
								: i === chart.ticks.length - 1
									? '-translate-x-full'
									: '-translate-x-1/2'}"
							style:left="{t.x}%"
						>
							{t.label}
						</span>
					{/each}
				</div>
			</figure>
		{:else}
			<p class="flex h-48 items-center justify-center text-base-content/80 sm:h-64">
				Chart unavailable right now.
			</p>
		{/if}
	</div>
</section>

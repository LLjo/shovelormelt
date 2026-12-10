<script lang="ts">
	import {
		SNOW_CONDITIONS,
		type Forecast,
		type Load,
		type PlannedPass,
		type SnowCondition
	} from '#lib/api.ts';
	import { depthChart, type ChartPoint } from '#lib/chart.ts';
	import { CONDITION_LABELS, formatCm, formatEffort, formatWait } from '#lib/format.ts';

	let {
		forecast,
		meltBy,
		nowCm,
		nowCondition,
		plan,
		shoveledAt = null,
		retryIn,
		onretry
	}: {
		forecast: Load<Forecast>;
		meltBy: string | null;
		/** The verdict's current depth; null while the verdict is still loading. */
		nowCm: number | null;
		nowCondition: SnowCondition | null;
		plan: PlannedPass[];
		/** When the user cleared the snow, as the verdict echoes it. */
		shoveledAt?: string | null;
		retryIn: number;
		onretry: () => void;
	} = $props();

	const chart = $derived(
		forecast.status === 'ready' && nowCm !== null
			? depthChart(forecast.data.hourly_projection, meltBy, nowCm, {
					plan,
					nowCondition,
					shoveledAt
				})
			: null
	);

	/** The point under the pointer or keyboard focus. */
	let active = $state<number | null>(null);
	const point = $derived<ChartPoint | null>(
		chart && active !== null ? (chart.points[active] ?? null) : null
	);

	function pick(e: PointerEvent) {
		if (!chart) return;
		const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
		const fraction = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
		active = Math.round(fraction * (chart.points.length - 1));
	}

	function step(e: KeyboardEvent) {
		if (!chart) return;
		const last = chart.points.length - 1;
		const moves: Record<string, number> = {
			ArrowLeft: (active ?? 0) - 1,
			ArrowRight: (active ?? -1) + 1,
			Home: 0,
			End: last
		};
		const next = moves[e.key];
		if (e.key === 'Escape') active = null;
		else if (next !== undefined) {
			e.preventDefault();
			active = Math.min(last, Math.max(0, next));
		}
	}

	function readout(p: ChartPoint): string {
		const what = p.condition === null ? 'no snow' : CONDITION_LABELS[p.condition].toLowerCase();
		return `${formatCm(p.cm)} · ${what}`;
	}

	function clearing(p: ChartPoint): string {
		if (p.effort === null) return p.label;
		return p.effort > 0 ? `${p.label} · ${formatEffort(p.effort)} to clear` : p.label;
	}
</script>

<section class="card bg-base-100 shadow" aria-labelledby="depth-chart-title">
	<div class="card-body gap-3 p-4 sm:p-6">
		<h2 id="depth-chart-title" class="card-title text-lg">Snow on the ground, next 48 h</h2>
		{#if forecast.status === 'error'}
			<div class="flex h-48 flex-col items-center justify-center gap-3 sm:h-64">
				<p class="grow-0 text-base-content/80">Chart unavailable right now.</p>
				<button type="button" class="btn btn-sm" disabled={retryIn > 0} onclick={onretry}>
					{retryIn > 0 ? `Try again in ${formatWait(retryIn)}` : 'Try again'}
				</button>
			</div>
		{:else if forecast.status !== 'ready' || nowCm === null}
			<div class="skeleton h-48 w-full sm:h-64" aria-hidden="true"></div>
		{:else if chart}
			<!-- DaisyUI styles `.card figure` as a centred flex box with overflow hidden; undo both. -->
			<figure class="m-0 block overflow-visible py-1">
				<!-- Shovel passes, numbered as in the plan. The user's own clearing is the dotted line. -->
				<div aria-hidden="true" class="relative ml-10 h-6">
					{#each chart.passes as p (p.n)}
						<span
							class="absolute top-0 badge -translate-x-1/2 badge-sm badge-neutral"
							style:left="{p.x}%"
						>
							{p.n}
						</span>
					{/each}
				</div>
				<div class="relative pl-10">
					<svg
						role="img"
						aria-label={chart.summary}
						viewBox="0 0 100 100"
						preserveAspectRatio="none"
						class="block h-40 w-full overflow-visible sm:h-56"
					>
						<g class="text-primary">
							<path d={chart.area} fill="currentColor" fill-opacity="0.12" />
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
						{#if chart.cleared}
							<line
								class="text-accent"
								x1={chart.cleared.x}
								x2={chart.cleared.x}
								y1="0"
								y2="100"
								stroke="currentColor"
								stroke-width="3"
								stroke-dasharray="1 4"
								stroke-linecap="round"
								vector-effect="non-scaling-stroke"
							/>
						{/if}
						{#each chart.passes as p (p.n)}
							<line
								class="text-base-content"
								x1={p.x}
								x2={p.x}
								y1="0"
								y2="100"
								stroke="currentColor"
								stroke-width="2"
								vector-effect="non-scaling-stroke"
							/>
						{/each}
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
					<!-- Hover and keyboard readout; every value is also in the table below. -->
					<div
						class="absolute inset-y-0 right-0 left-10 cursor-crosshair rounded focus-visible:outline-2 focus-visible:outline-primary"
						role="slider"
						tabindex="0"
						aria-label="Hour on the chart"
						aria-valuemin={0}
						aria-valuemax={chart.points.length - 1}
						aria-valuenow={active ?? 0}
						aria-valuetext={point ? `${point.label}: ${readout(point)}` : 'Use the arrow keys'}
						onpointermove={pick}
						onpointerdown={pick}
						onpointerleave={() => (active = null)}
						onkeydown={step}
						onblur={() => (active = null)}
					>
						{#if point}
							<div
								class="pointer-events-none absolute inset-y-0 w-px bg-base-content/40"
								style:left="{point.x}%"
							></div>
							<div
								class="pointer-events-none absolute top-1 z-10 rounded-box bg-base-200 px-2 py-1 text-xs whitespace-nowrap shadow"
								class:-translate-x-full={point.x > 50}
								style:left="{point.x}%"
							>
								<p class="font-semibold">{readout(point)}</p>
								<p class="text-base-content/80">{clearing(point)}</p>
							</div>
						{/if}
					</div>
				</div>
				<!-- Snow condition by hour. -->
				<div aria-hidden="true" class="relative mt-1 ml-10 h-2">
					{#each chart.bands as b (b.x)}
						<div class="absolute inset-y-0 px-px" style:left="{b.x}%" style:width="{b.width}%">
							<div
								class="h-full rounded-sm"
								style:background-color="var(--condition-{b.condition})"
							></div>
						</div>
					{/each}
				</div>
				<div aria-hidden="true" class="relative mt-1 ml-10 h-4 text-xs text-base-content/80">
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
				<!-- Legend. -->
				<div class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-base-content/80">
					{#if chart.cleared}
						<span class="flex items-center gap-1">
							<span class="inline-block h-3 border-l-3 border-dotted border-accent"></span>
							You cleared it {chart.cleared.label}
						</span>
					{/if}
					{#if chart.passes.length > 0}
						<span class="flex items-center gap-1">
							<span class="inline-block h-3 w-0.5 bg-base-content"></span> Shovel
						</span>
					{/if}
					{#each SNOW_CONDITIONS as c (c)}
						<span class="flex items-center gap-1">
							<span
								class="inline-block h-2 w-3 rounded-sm"
								style:background-color="var(--condition-{c})"
							></span>
							{CONDITION_LABELS[c]}
						</span>
					{/each}
				</div>
				<details class="mt-2 text-sm">
					<summary class="cursor-pointer text-base-content/80">Show as a table</summary>
					<table class="table mt-1 table-xs">
						<thead>
							<tr>
								<th scope="col">Time</th>
								<th scope="col">Depth</th>
								<th scope="col">Snow</th>
								<th scope="col">To clear it</th>
							</tr>
						</thead>
						<tbody>
							{#each chart.points as p (p.x)}
								<tr>
									<td>{p.label}</td>
									<td>{formatCm(p.cm)}</td>
									<td>{p.condition === null ? '—' : CONDITION_LABELS[p.condition]}</td>
									<td>{p.effort ? formatEffort(p.effort) : '—'}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</details>
			</figure>
		{:else}
			<p class="flex h-48 items-center justify-center text-base-content/80 sm:h-64">
				Chart unavailable right now.
			</p>
		{/if}
	</div>
</section>

<script lang="ts">
	import type { Anchor, ChartPoint, PlanChart } from '#lib/chart.ts';
	import { CONDITION_LABELS, formatCm, formatEffort } from '#lib/format.ts';

	let { chart, tall = true }: { chart: PlanChart; tall?: boolean } = $props();

	const SHIFT: Record<Anchor, string> = {
		start: '',
		center: '-translate-x-1/2',
		end: '-translate-x-full'
	};

	/** The point under the pointer or keyboard focus. */
	let active = $state<number | null>(null);
	const point = $derived<ChartPoint | null>(
		active === null ? null : (chart.points[active] ?? null)
	);

	function pick(e: PointerEvent) {
		const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
		const fraction = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
		active = Math.round(fraction * (chart.points.length - 1));
	}

	function step(e: KeyboardEvent) {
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
		return `${chart.hasPlan ? 'If you leave it: ' : ''}${formatCm(p.cm)}, ${what}`;
	}

	function clearing(p: ChartPoint): string {
		if (p.effort === null || p.effort <= 0) return p.label;
		return `${p.label} · ${formatEffort(p.effort)} to clear`;
	}
</script>

<figure class="m-0 block overflow-visible">
	<!-- What to do, right above where it happens. -->
	<div aria-hidden="true" class="relative ml-9 h-14">
		{#each chart.passes as p (p.x)}
			<div
				class="absolute bottom-1 rounded-box bg-(--step-action) px-2 py-1 text-xs leading-tight whitespace-nowrap text-primary-content shadow-sm {SHIFT[
					p.anchor
				]}"
				style:left="{p.x}%"
			>
				<!-- "Shovel" only where there is room for two of them. -->
				<p class="font-bold"><span class="mr-1 hidden sm:inline">Shovel</span>{p.time}</p>
				<p>{p.minutes}</p>
			</div>
		{/each}
		{#if chart.gone}
			<div
				class="absolute bottom-1 rounded-box bg-success px-2 py-1 text-xs leading-tight whitespace-nowrap text-success-content {SHIFT[
					chart.gone.anchor
				]}"
				style:left="{chart.gone.x}%"
			>
				<p class="font-bold">Gone</p>
				<p>{chart.gone.time}</p>
			</div>
		{/if}
	</div>

	<!-- Snow or rain falling. -->
	<div aria-hidden="true" class="relative ml-9 h-5">
		{#each chart.weather as w (`${w.kind}${w.x}`)}
			<div
				class="absolute inset-y-0 flex items-center overflow-hidden rounded-sm px-1 text-xs font-semibold whitespace-nowrap {w.kind ===
				'snow'
					? 'bg-info/25'
					: 'bg-base-content/15'}"
				style:left="{w.x}%"
				style:width="{w.width}%"
			>
				{w.kind === 'snow' ? 'Snow' : 'Rain'}
			</div>
		{/each}
	</div>

	<div class="relative mt-1 pl-9">
		<!-- Nights shaded, day parts named. -->
		<div aria-hidden="true" class="absolute inset-y-0 right-0 left-9">
			{#each chart.parts as d (d.x)}
				<div
					class="absolute inset-y-0 {d.night ? 'bg-base-content/6' : ''}"
					style:left="{d.x}%"
					style:width="{d.width}%"
				>
					<span
						class="absolute top-1 left-1 text-xs font-semibold text-base-content/70 {d.hours < 6
							? 'hidden sm:inline'
							: ''}"
					>
						{d.label}
					</span>
				</div>
			{/each}
		</div>
		<svg
			role="img"
			aria-label={chart.summary}
			viewBox="0 0 100 100"
			preserveAspectRatio="none"
			class="relative block w-full overflow-visible {tall ? 'h-56 sm:h-80' : 'h-44 sm:h-60'}"
		>
			<g class="text-primary">
				<path d={chart.area} fill="currentColor" fill-opacity="0.15" />
				<path
					d={chart.line}
					fill="none"
					stroke="currentColor"
					stroke-width="3"
					stroke-linejoin="round"
					vector-effect="non-scaling-stroke"
				/>
			</g>
			{#if chart.hasPlan}
				<!-- What happens if you leave it. -->
				<path
					class="text-base-content/50"
					d={chart.leave}
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-dasharray="5 5"
					vector-effect="non-scaling-stroke"
				/>
			{/if}
			<line
				class="text-base-content/30"
				x1="0"
				x2="100"
				y1="100"
				y2="100"
				stroke="currentColor"
				vector-effect="non-scaling-stroke"
			/>
			{#each chart.passes as p (p.x)}
				<line
					class="text-primary"
					x1={p.x}
					x2={p.x}
					y1="0"
					y2="100"
					stroke="currentColor"
					stroke-width="2"
					vector-effect="non-scaling-stroke"
				/>
			{/each}
			{#if chart.gone}
				<line
					class="text-success"
					x1={chart.gone.x}
					x2={chart.gone.x}
					y1="0"
					y2="100"
					stroke="currentColor"
					stroke-width="2"
					stroke-dasharray="4 4"
					vector-effect="non-scaling-stroke"
				/>
			{/if}
		</svg>

		<div aria-hidden="true" class="absolute inset-y-0 right-0 left-9">
			<!-- Now: a dot on the line at the left edge. -->
			<div
				class="absolute left-0 size-3 -translate-x-1/2 translate-y-1/2 rounded-full bg-primary ring-4 ring-primary/30"
				style:bottom="{100 - chart.now.y}%"
			></div>
			<div
				class="absolute left-2 rounded bg-base-100/80 px-1 text-xs font-bold"
				style:bottom="calc({100 - chart.now.y}% + 0.5rem)"
			>
				{chart.now.label}
			</div>
			{#each chart.notes as n (n.x)}
				<span
					class="absolute top-6 rounded bg-base-100/80 px-1 text-xs font-semibold text-base-content/80 {SHIFT[
						n.anchor
					]}"
					style:left="{n.x}%"
				>
					{n.text}
				</span>
			{/each}
		</div>
		<div aria-hidden="true" class="text-xs text-base-content/80">
			<span class="absolute top-0 left-0 -translate-y-1/2">{chart.max} cm</span>
			<span class="absolute bottom-0 left-0 translate-y-1/2">0</span>
		</div>

		<!-- Hover and keyboard readout; every value is also in the table under More. -->
		<div
			class="absolute inset-y-0 right-0 left-9 cursor-crosshair rounded focus-visible:outline-2 focus-visible:outline-primary"
			role="slider"
			tabindex="0"
			aria-label="Hour on the chart"
			aria-valuemin={0}
			aria-valuemax={chart.points.length - 1}
			aria-valuenow={active ?? 0}
			aria-valuetext={`${(point ?? chart.points[0])?.label}: ${readout(point ?? chart.points[0]!)}`}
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

	<div aria-hidden="true" class="relative mt-1 ml-9 h-4 text-xs text-base-content/80">
		{#each chart.ticks as t (t.x)}
			<span
				class="absolute -translate-x-1/2 whitespace-nowrap {t.primary || chart.windowHours <= 30
					? ''
					: 'hidden sm:block'}"
				style:left="{t.x}%"
			>
				{t.label}
			</span>
		{/each}
	</div>

	<figcaption class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-base-content/80">
		<span class="flex items-center gap-1">
			<span class="inline-block h-0.5 w-4 bg-primary"></span>
			{chart.hasPlan ? 'Snow if you shovel' : 'Snow on the ground'}
		</span>
		{#if chart.hasPlan}
			<span class="flex items-center gap-1">
				<span class="inline-block w-4 border-t-2 border-dashed border-base-content/50"></span>
				If you leave it
			</span>
		{/if}
	</figcaption>
</figure>

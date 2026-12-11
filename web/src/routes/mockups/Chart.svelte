<script lang="ts">
	import { niceMax } from '#lib/chart.ts';
	import { formatCm, roughMinutes } from '#lib/format.ts';
	import {
		clockAt,
		DAY_PARTS,
		goMinutes,
		HOURS,
		withPlan,
		type Plan,
		type Situation
	} from './v2.ts';

	let {
		s,
		plan,
		area,
		tall = false,
		days = false,
		callouts = true
	}: {
		s: Situation;
		plan: Plan;
		area: number;
		/** The centrepiece: taller. */
		tall?: boolean;
		/** Shade the nights and name the day parts on the chart. */
		days?: boolean;
		/** Say time and minutes above each shovel line; else a small badge with the time. */
		callouts?: boolean;
	} = $props();

	// A phone shows the next 30 hours, so the first hours are not squeezed into a corner.
	let width = $state(1280);
	const hours = $derived(width < 640 ? 30 : HOURS);
	const depth = $derived(s.depth.slice(0, hours + 1));
	const goes = $derived(plan.goes.filter((g) => g.at <= hours));
	const weather = $derived(
		s.weather.filter((w) => w.from < hours).map((w) => ({ ...w, to: Math.min(w.to, hours) }))
	);
	const parts = $derived(
		DAY_PARTS.filter((d) => d.from < hours).map((d) => ({ ...d, to: Math.min(d.to, hours) }))
	);
	const notes = $derived(s.notes.filter((n) => n.at < hours));
	const meltAt = $derived(s.meltAt !== null && s.meltAt <= hours ? s.meltAt : null);

	const x = (h: number) => (h / hours) * 100;
	const max = $derived(niceMax(Math.max(...depth) * 1.15));
	const y = (cm: number) => 100 - (cm / max) * 100;
	const path = (pts: [number, number][]) =>
		pts.map(([h, cm], i) => `${i ? 'L' : 'M'}${x(h)} ${y(cm)}`).join(' ');

	const line = $derived(path(withPlan(depth, goes)));
	const fill = $derived(`${line} L100 100 L0 100 Z`);
	const leave = $derived(path(depth.map((cm, h) => [h, cm])));
	const hasPlan = $derived(goes.length > 0);

	/** Left-align near the left edge, right-align near the right, else centre. */
	const anchor = (px: number) =>
		px < 12 ? '' : px > 88 ? '-translate-x-full' : '-translate-x-1/2';

	const ticks = $derived([2, 8, 14, 20, 26, 32, 38, 44].filter((t) => t < hours));
	const summary = $derived(
		`Snow on the driveway over the next ${hours} hours: ${formatCm(s.depth[0]!)} now` +
			goes.map((g) => `, shovel at ${clockAt(g.at)}`).join('') +
			(meltAt === null ? '' : `, all melted by ${clockAt(meltAt)}`) +
			'.'
	);
</script>

<svelte:window bind:innerWidth={width} />

<figure class="m-0 block overflow-visible">
	<!-- What to do, right above where it happens. -->
	<div aria-hidden="true" class="relative ml-9 {callouts ? 'h-14' : 'h-7'}">
		{#each goes as g (g.at)}
			{#if callouts}
				<div
					class="absolute bottom-1 rounded-box bg-(--step-action) px-2 py-1 text-xs leading-tight whitespace-nowrap text-primary-content shadow-sm {anchor(
						x(g.at)
					)}"
					style:left="{x(g.at)}%"
				>
					<!-- "Shovel" only where there is room for two of them. -->
					<p class="font-bold"><span class="mr-1 hidden sm:inline">Shovel</span>{clockAt(g.at)}</p>
					<p>{roughMinutes(goMinutes(g, area))}</p>
				</div>
			{:else}
				<span
					class="absolute bottom-1 badge badge-sm font-semibold badge-primary {anchor(x(g.at))}"
					style:left="{x(g.at)}%"
				>
					{clockAt(g.at)}
				</span>
			{/if}
		{/each}
		{#if meltAt !== null}
			<div
				class="absolute bottom-1 rounded-box bg-success px-2 py-1 text-xs leading-tight whitespace-nowrap text-success-content {anchor(
					x(meltAt)
				)}"
				style:left="{x(meltAt)}%"
			>
				<p class="font-bold">Gone</p>
				{#if callouts}<p>{clockAt(meltAt)}</p>{/if}
			</div>
		{/if}
	</div>

	<!-- Snow or rain falling. -->
	<div aria-hidden="true" class="relative ml-9 h-5">
		{#each weather as w (w.from)}
			<div
				class="absolute inset-y-0 flex items-center overflow-hidden rounded-sm px-1 text-xs font-semibold whitespace-nowrap {w.kind ===
				'snow'
					? 'bg-info/25'
					: 'bg-base-content/15'}"
				style:left="{x(w.from)}%"
				style:width="{x(w.to - w.from)}%"
			>
				{w.kind === 'snow' ? 'Snow' : 'Rain'}
			</div>
		{/each}
	</div>

	<div class="relative mt-1 pl-9">
		{#if days}
			<!-- Nights shaded, day parts named. -->
			<div aria-hidden="true" class="absolute inset-y-0 right-0 left-9">
				{#each parts as d (d.from)}
					<div
						class="absolute inset-y-0 {d.night ? 'bg-base-content/6' : ''}"
						style:left="{x(d.from)}%"
						style:width="{x(d.to - d.from)}%"
					>
						<span
							class="absolute top-1 left-1 text-xs font-semibold text-base-content/70 {d.to -
								d.from <
							6
								? 'hidden sm:inline'
								: ''}"
						>
							{d.label}
						</span>
					</div>
				{/each}
			</div>
		{/if}
		<svg
			role="img"
			aria-label={summary}
			viewBox="0 0 100 100"
			preserveAspectRatio="none"
			class="relative block w-full overflow-visible {tall ? 'h-56 sm:h-80' : 'h-44 sm:h-60'}"
		>
			<g class="text-primary">
				<path d={fill} fill="currentColor" fill-opacity="0.15" />
				<path
					d={line}
					fill="none"
					stroke="currentColor"
					stroke-width="3"
					stroke-linejoin="round"
					vector-effect="non-scaling-stroke"
				/>
			</g>
			{#if hasPlan}
				<!-- What happens if you leave it. -->
				<path
					class="text-base-content/50"
					d={leave}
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
			{#each goes as g (g.at)}
				<line
					class="text-primary"
					x1={x(g.at)}
					x2={x(g.at)}
					y1="0"
					y2="100"
					stroke="currentColor"
					stroke-width="2"
					vector-effect="non-scaling-stroke"
				/>
			{/each}
			{#if meltAt !== null}
				<line
					class="text-success"
					x1={x(meltAt)}
					x2={x(meltAt)}
					y1="0"
					y2="100"
					stroke="currentColor"
					stroke-width="2"
					stroke-dasharray="4 4"
					vector-effect="non-scaling-stroke"
				/>
			{/if}
		</svg>
		<!-- Now: a dot on the line at the left edge. -->
		<div
			aria-hidden="true"
			class="absolute left-9 size-3 -translate-x-1/2 translate-y-1/2 rounded-full bg-primary ring-4 ring-primary/30"
			style:bottom="{100 - y(s.depth[0]!)}%"
		></div>
		<div
			aria-hidden="true"
			class="absolute left-11 rounded bg-base-100/80 px-1 text-xs font-bold"
			style:bottom="calc({100 - y(s.depth[0]!)}% + 0.5rem)"
		>
			Now {formatCm(s.depth[0]!)}
		</div>
		{#each notes as n (n.at)}
			<span
				aria-hidden="true"
				class="absolute top-6 rounded bg-base-100/80 px-1 text-xs font-semibold text-base-content/80 {anchor(
					x(n.at)
				)}"
				style:left="calc(2.25rem + (100% - 2.25rem) * {n.at / hours})"
			>
				{n.text}
			</span>
		{/each}
		<div aria-hidden="true" class="text-xs text-base-content/80">
			<span class="absolute top-0 left-0 -translate-y-1/2">{max} cm</span>
			<span class="absolute bottom-0 left-0 translate-y-1/2">0</span>
		</div>
	</div>

	<div aria-hidden="true" class="relative mt-1 ml-9 h-4 text-xs text-base-content/80">
		{#each ticks as t, i (t)}
			<span
				class="absolute -translate-x-1/2 whitespace-nowrap {i % 2 || hours <= 30
					? ''
					: 'hidden sm:block'}"
				style:left="{x(t)}%"
			>
				{clockAt(t)}
			</span>
		{/each}
	</div>

	<figcaption class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-base-content/80">
		<span class="flex items-center gap-1">
			<span class="inline-block h-0.5 w-4 bg-primary"></span>
			{hasPlan ? 'Snow if you shovel' : 'Snow on the ground'}
		</span>
		{#if hasPlan}
			<span class="flex items-center gap-1">
				<span class="inline-block w-4 border-t-2 border-dashed border-base-content/50"></span>
				If you leave it
			</span>
		{/if}
	</figcaption>
</figure>

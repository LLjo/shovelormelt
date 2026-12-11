<script lang="ts">
	import { formatCm, roughMinutes } from '#lib/format.ts';
	import Chart from '../Chart.svelte';
	import More from '../More.svelte';
	import Shell from '../Shell.svelte';
	import ShoveledMock from '../ShoveledMock.svelte';
	import {
		AREA_MAX,
		AREA_MIN,
		clockAt,
		goMinutes,
		planFor,
		planMinutes,
		type Plan,
		type Situation
	} from '../v2.ts';

	// Sizes people know, not square metres.
	const SIZES = [
		{ m2: 20, label: '1 car' },
		{ m2: 50, label: '2 cars' },
		{ m2: 100, label: 'Big' }
	];

	function tone(s: Situation, plan: Plan): string {
		if (plan.goes.length > 0) return 'bg-(--step-action) text-primary-content';
		if (s.meltAt !== null) return 'bg-success text-success-content';
		return 'bg-base-100';
	}

	function facts(s: Situation, plan: Plan, area: number): { label: string; value: string }[] {
		if (plan.goes.length > 0) {
			return [
				{ label: 'When', value: plan.goes.map((g) => clockAt(g.at)).join(' + ') },
				{ label: 'Work', value: roughMinutes(planMinutes(plan, area)) }
			];
		}
		if (s.meltAt !== null && s.saves) {
			return [
				{ label: 'Gone by', value: clockAt(s.meltAt) },
				{ label: 'Saves you', value: roughMinutes(goMinutes(s.saves, area)) }
			];
		}
		return [
			{ label: 'Snow now', value: formatCm(s.depth[0]!) },
			{ label: 'Work', value: 'None' }
		];
	}
</script>

<!-- C · One word: a coloured card with one word and two numbers; the chart beside it. -->
<Shell name="C · One word">
	{#snippet children(s, area, setArea)}
		{@const plan = planFor(s, area)}
		<article class="grid gap-4 lg:grid-cols-[22rem_1fr] lg:items-start">
			<div class="flex flex-col gap-4">
				<section class="card shadow-sm {tone(s, plan)}">
					<div class="card-body gap-2 p-5">
						<h1 class="text-5xl leading-none font-black sm:text-6xl">{plan.word}</h1>
						<p class="text-xl font-semibold">{plan.wordSub}</p>
						<p class="text-pretty opacity-90">{plan.why}</p>
						<!-- The buttons take the card's text colour, light or dark. -->
						<div class="pt-2 [&_.btn]:border-current [&_.btn]:text-current">
							<ShoveledMock />
						</div>
					</div>
				</section>

				<dl class="grid grid-cols-2 gap-2">
					{#each facts(s, plan, area) as f (f.label)}
						<div class="rounded-box bg-base-100 p-3 shadow-sm">
							<dt class="text-sm text-base-content/80">{f.label}</dt>
							<dd class="text-2xl font-black">{f.value}</dd>
						</div>
					{/each}
				</dl>

				<!-- The driveway, asked as a question with sizes people know. -->
				<div
					role="group"
					aria-labelledby="area-title"
					class="rounded-box bg-base-100 p-4 shadow-sm"
				>
					<h2 id="area-title" class="mb-2 font-semibold">How big is your driveway?</h2>
					<div class="grid grid-cols-3 gap-2">
						{#each SIZES as size (size.m2)}
							<button
								type="button"
								class="btn h-auto flex-col gap-0 py-2 {area === size.m2
									? 'btn-primary'
									: 'btn-outline'}"
								aria-pressed={area === size.m2}
								onclick={() => setArea(size.m2)}
							>
								<span>{size.label}</span>
								<span class="text-xs font-normal">{size.m2} m²</span>
							</button>
						{/each}
					</div>
					<label class="mt-3 flex items-center gap-2 text-sm">
						Or exactly
						<span class="input input-sm w-28">
							<input
								type="number"
								inputmode="numeric"
								aria-label="Driveway size in square metres"
								min={AREA_MIN}
								max={AREA_MAX}
								value={area}
								onchange={(e) => setArea(e.currentTarget.valueAsNumber)}
							/>
							<span>m²</span>
						</span>
					</label>
				</div>
			</div>

			<div class="flex flex-col gap-4">
				<section class="card bg-base-100 shadow-sm" aria-labelledby="chart-title">
					<div class="card-body gap-2 p-3 sm:p-6">
						<h2 id="chart-title" class="font-semibold">Snow on your driveway, next 2 days</h2>
						<Chart {s} {plan} {area} tall days />
					</div>
				</section>
				<More {s} />
			</div>
		</article>
	{/snippet}
</Shell>

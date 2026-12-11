<script lang="ts">
	import { formatEffort, roughMinutes } from '#lib/format.ts';
	import Chart from '../Chart.svelte';
	import More from '../More.svelte';
	import Shell from '../Shell.svelte';
	import ShoveledMock from '../ShoveledMock.svelte';
	import { AREA_MAX, AREA_MIN, goMinutes, planFor, planMinutes, type Plan } from '../v2.ts';

	const SLOTS = ['Now', 'Today', 'Tonight', 'Tomorrow'];

	/** Minutes for the strip slot that is the n-th go of the plan. */
	function slotMinutes(plan: Plan, slot: number, area: number): string | null {
		const go = plan.goes[plan.act.indexOf(slot)];
		return go ? roughMinutes(goMinutes(go, area)) : null;
	}
</script>

<!-- B · Now, today, tonight, tomorrow: the answer, then four boxes in time order, then the chart. -->
<Shell name="B · Four boxes">
	{#snippet children(s, area, setArea)}
		{@const plan = planFor(s, area)}
		<article class="flex flex-col gap-4">
			<div class="space-y-1">
				<h1 class="text-4xl font-black text-balance sm:text-5xl">{plan.answer}</h1>
				{#if plan.when}
					<p class="text-xl font-semibold">{plan.when}</p>
				{/if}
				<p class="text-lg text-pretty text-base-content/80">{plan.why}</p>
				<div class="pt-2">
					<ShoveledMock />
				</div>
			</div>

			<ol class="grid grid-cols-2 gap-2 sm:grid-cols-4" aria-label="What happens">
				{#each plan.strip as text, i (i)}
					{@const mine = plan.act.includes(i)}
					{@const minutes = slotMinutes(plan, i, area)}
					<li
						class="flex min-h-24 flex-col gap-1 rounded-box p-3 shadow-sm {mine
							? 'bg-(--step-action) text-primary-content'
							: 'bg-base-100'}"
					>
						<span class="text-sm {mine ? '' : 'text-base-content/80'}">
							{SLOTS[i]}{#if i < SLOTS.length - 1}<span aria-hidden="true" class="ml-1">
									→
								</span>{/if}
						</span>
						<span class="text-lg leading-snug font-bold text-balance">
							{#if mine}<span class="sr-only">Your job: </span>{/if}{text}
						</span>
						{#if minutes}
							<span class="text-sm">{minutes}</span>
						{/if}
					</li>
				{/each}
			</ol>

			<section class="card bg-base-100 shadow-sm" aria-labelledby="chart-title">
				<div class="card-body gap-2 p-3 sm:p-6">
					<h2 id="chart-title" class="font-semibold">Snow on your driveway</h2>
					<Chart {s} {plan} {area} callouts={false} />
				</div>
			</section>

			<!-- The driveway: a slider for the usual sizes, a box for the exact number. -->
			<section class="card bg-base-100 shadow-sm" aria-labelledby="area-title">
				<div class="card-body gap-3 p-4 sm:flex-row sm:items-center sm:gap-6 sm:p-6">
					<div class="flex-1 space-y-2">
						<h2 id="area-title" class="font-semibold">Your driveway</h2>
						<div class="flex items-center gap-3">
							<input
								type="range"
								class="range flex-1 range-sm range-primary"
								aria-label="Driveway size"
								min="10"
								max="200"
								step="5"
								value={Math.min(200, area)}
								oninput={(e) => setArea(e.currentTarget.valueAsNumber)}
							/>
							<label class="input input-sm w-28 shrink-0">
								<span class="sr-only">Driveway size in square metres</span>
								<input
									type="number"
									inputmode="numeric"
									min={AREA_MIN}
									max={AREA_MAX}
									value={area}
									onchange={(e) => setArea(e.currentTarget.valueAsNumber)}
								/>
								<span>m²</span>
							</label>
						</div>
					</div>
					<p class="text-lg font-bold sm:w-56 sm:text-right">
						{#if plan.goes.length > 0}
							{formatEffort(planMinutes(plan, area))} of work
						{:else if s.saves}
							Saves you {formatEffort(goMinutes(s.saves, area))}
						{:else}
							No work
						{/if}
					</p>
				</div>
			</section>

			<More {s} />
		</article>
	{/snippet}
</Shell>

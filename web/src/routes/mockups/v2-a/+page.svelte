<script lang="ts">
	import { formatEffort } from '#lib/format.ts';
	import Chart from '../Chart.svelte';
	import More from '../More.svelte';
	import Shell from '../Shell.svelte';
	import ShoveledMock from '../ShoveledMock.svelte';
	import { AREA_MAX, AREA_MIN, goMinutes, planFor, planMinutes } from '../v2.ts';

	let editing = $state(false);
</script>

<!-- A · Graph first: a short answer, then one big chart that shows when to shovel. -->
<Shell name="A · Graph first">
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

			<section class="card bg-base-100 shadow-sm" aria-label="Snow on your driveway">
				<div class="card-body gap-3 p-3 sm:p-6">
					<Chart {s} {plan} {area} tall days />

					<!-- How much work, and for what size: the size is one tap away. -->
					<div
						class="flex flex-wrap items-center gap-x-2 gap-y-2 border-t border-base-300 pt-3 text-base"
					>
						<span class="font-semibold">
							{#if plan.goes.length > 0}
								{formatEffort(planMinutes(plan, area))} of work
							{:else if s.saves}
								Saves you {formatEffort(goMinutes(s.saves, area))}
							{:else}
								No work today
							{/if}
						</span>
						<span class="text-base-content/80">for your</span>
						{#if editing}
							<form
								class="flex items-center gap-2"
								onsubmit={(e) => {
									e.preventDefault();
									editing = false;
								}}
							>
								<label class="input input-sm w-32">
									<span class="sr-only">Driveway size</span>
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
								<button type="submit" class="btn btn-sm">Done</button>
							</form>
						{:else}
							<button type="button" class="link font-semibold" onclick={() => (editing = true)}>
								{area} m² driveway
							</button>
						{/if}
					</div>
				</div>
			</section>

			<More {s} />
		</article>
	{/snippet}
</Shell>

<script lang="ts">
	import type { Alternative, Verdict, VerdictKind } from '#lib/api.ts';
	import {
		CONDITION_LABELS,
		confidence,
		dayClock,
		formatCm,
		formatEffort,
		headline,
		list,
		passClock
	} from '#lib/format.ts';

	let { verdict }: { verdict: Verdict } = $props();

	// Literal class strings so Tailwind picks them up.
	const COLORS: Record<VerdictKind, string> = {
		no_snow: 'bg-base-300 text-base-content',
		skip_it_melts: 'bg-success text-success-content',
		shovel_now: 'bg-warning text-warning-content',
		shovel_later: 'bg-info text-info-content',
		shovel_twice: 'bg-warning text-warning-content'
	};

	const head = $derived(headline(verdict));
	const conf = $derived(confidence(verdict.confidence));
	const effort = $derived(verdict.plan.reduce((sum, p) => sum + p.expected_effort, 0));
	const condition = $derived(
		verdict.snow_condition_now === null ? null : CONDITION_LABELS[verdict.snow_condition_now]
	);
	const third = $derived.by(() => {
		if (verdict.verdict === 'skip_it_melts') {
			return {
				title: 'Melts below 1 cm',
				value: verdict.melt_by === null ? '—' : dayClock(verdict.melt_by)
			};
		}
		return { title: 'Shovelling', value: verdict.plan.length > 0 ? formatEffort(effort) : 'None' };
	});

	function describe(a: Alternative): string {
		if (a.plan.length === 0) return 'Leave it';
		return `Shovel ${list(a.plan.map((p) => passClock(p, verdict.generated_at)))}`;
	}
</script>

<article class="space-y-2">
	<div class="card shadow {COLORS[verdict.verdict]}">
		<div class="card-body gap-3 p-6">
			<h2 class="text-4xl font-black sm:text-5xl">{head.title}</h2>
			{#if head.detail}
				<p class="text-lg font-semibold">{head.detail}</p>
			{/if}
			<p class="text-base">{verdict.reason}</p>
			<div>
				<span class="badge badge-outline">{conf.label} · {conf.percent}%</span>
			</div>
		</div>
	</div>

	{#if verdict.plan.length > 0 || verdict.alternatives.length > 0}
		<section class="card bg-base-100 shadow" aria-labelledby="plan-title">
			<div class="card-body gap-3 p-4 sm:p-6">
				<h2 id="plan-title" class="card-title text-lg">The plan</h2>
				{#if verdict.plan.length > 0}
					<ol class="space-y-2">
						{#each verdict.plan as pass, i (pass.at)}
							<li class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
								<!-- Numbered like the markers on the chart. -->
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
				{:else}
					<p>Leave it.</p>
				{/if}
				{#if verdict.alternatives.length > 0}
					<div>
						<h3 class="text-sm font-semibold">Instead</h3>
						<ul class="mt-1 space-y-1 text-sm text-base-content/80">
							{#each verdict.alternatives as alternative, i (i)}
								<li>
									{describe(alternative)}:
									{alternative.expected_effort > 0
										? `${formatEffort(alternative.expected_effort)} in all`
										: 'no shovelling'}
								</li>
							{/each}
						</ul>
					</div>
				{/if}
			</div>
		</section>
	{/if}

	<dl class="stats stats-vertical w-full bg-base-100 shadow sm:stats-horizontal">
		<div class="stat">
			<dt class="stat-title">On the ground</dt>
			<dd class="stat-value text-2xl">{formatCm(verdict.current_snow_cm)}</dd>
			{#if condition}
				<dd class="stat-desc">{condition}</dd>
			{/if}
		</div>
		<div class="stat">
			<dt class="stat-title">New snow, next 24 h</dt>
			<dd class="stat-value text-2xl">{formatCm(verdict.new_snow_next_24h_cm)}</dd>
		</div>
		<div class="stat">
			<dt class="stat-title">{third.title}</dt>
			<dd class="stat-value text-2xl">{third.value}</dd>
		</div>
	</dl>
	<p class="px-1 text-xs text-base-content/80">
		Times are local to the location. Effort is rough minutes for a 50 m² driveway.
	</p>
</article>

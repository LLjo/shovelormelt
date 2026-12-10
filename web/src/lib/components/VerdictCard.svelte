<script lang="ts">
	import type { Alternative, Verdict, VerdictKind } from '#lib/api.ts';
	import {
		CONDITION_LABELS,
		cleared,
		confidence,
		dayClock,
		formatCm,
		formatEffort,
		headline,
		passTimes,
		reasonBody
	} from '#lib/format.ts';

	import { fromLocalInput, isFresh, MAX_AGE_MS, toLocalInput } from '#lib/shoveled.ts';

	let {
		verdict,
		offsetMinutes,
		onshoveled,
		onundo
	}: {
		verdict: Verdict;
		/** The location's UTC offset: the time picker is in the location's time, like the rest. */
		offsetMinutes: number;
		/** The user cleared the snow at this time, in UTC milliseconds. */
		onshoveled: (utcMs: number) => void;
		onundo: () => void;
	} = $props();

	const clearedText = $derived(cleared(verdict));
	const reason = $derived(reasonBody(verdict));
	let picking = $state(false);
	let picked = $state('');
	let pickMin = $state('');
	let pickMax = $state('');
	let pickError = $state<string | null>(null);

	function openPicker() {
		const now = Date.now();
		pickMin = toLocalInput(now - MAX_AGE_MS + 60_000, offsetMinutes);
		pickMax = toLocalInput(now, offsetMinutes);
		// The start of the current hour, as a starting point.
		picked = `${pickMax.slice(0, 14)}00`;
		pickError = null;
		picking = true;
	}

	function submitPick(e: SubmitEvent) {
		e.preventDefault();
		const now = Date.now();
		const at = fromLocalInput(picked, offsetMinutes);
		if (at === null || !isFresh(at, now)) {
			pickError = 'Pick a time within the last 72 hours.';
			return;
		}
		picking = false;
		onshoveled(Math.min(at, now));
	}

	// Literal class strings so Tailwind picks them up.
	const COLORS: Record<VerdictKind, string> = {
		no_snow: 'bg-base-300 text-base-content',
		no_need: 'bg-success text-success-content',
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
				title: 'Melted by',
				value: verdict.melt_by === null ? '—' : dayClock(verdict.melt_by)
			};
		}
		return { title: 'Shovelling', value: verdict.plan.length > 0 ? formatEffort(effort) : 'None' };
	});

	function describe(a: Alternative): string {
		if (a.plan.length === 0) return 'Leave it';
		return `Shovel ${passTimes(a.plan, verdict.generated_at)}`;
	}
</script>

<article class="space-y-2">
	<div class="card shadow {COLORS[verdict.verdict]}">
		<div class="card-body gap-3 p-6">
			<h2 class="text-4xl font-black sm:text-5xl">{head.title}</h2>
			{#if head.detail}
				<p class="text-lg font-semibold">{head.detail}</p>
			{/if}
			{#if reason}
				<p class="text-base">{reason}</p>
			{/if}
			<div>
				<span class="badge badge-outline">{conf.label} · {conf.percent}%</span>
			</div>
			<div class="flex flex-wrap items-center gap-x-3 gap-y-2">
				{#if clearedText}
					<p class="font-semibold">{clearedText}</p>
					<button type="button" class="link text-sm" onclick={onundo}>Undo</button>
				{:else}
					<button type="button" class="btn btn-sm" onclick={() => onshoveled(Date.now())}>
						It's shoveled
					</button>
					<button
						type="button"
						class="btn btn-ghost btn-sm"
						aria-expanded={picking}
						aria-controls="shoveled-picker"
						onclick={() => (picking ? (picking = false) : openPicker())}
					>
						Earlier…
					</button>
				{/if}
			</div>
			{#if picking && !clearedText}
				<form
					id="shoveled-picker"
					class="flex flex-wrap items-end gap-2"
					novalidate
					onsubmit={submitPick}
				>
					<label class="flex flex-col gap-1 text-sm">
						When did you clear it? (local time there)
						<input
							type="datetime-local"
							class="input input-sm text-base-content"
							min={pickMin}
							max={pickMax}
							bind:value={picked}
							required
						/>
					</label>
					<button type="submit" class="btn btn-sm">Save</button>
					<button type="button" class="btn btn-ghost btn-sm" onclick={() => (picking = false)}>
						Cancel
					</button>
					{#if pickError}
						<p class="w-full text-sm font-semibold" role="alert">{pickError}</p>
					{/if}
				</form>
			{/if}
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

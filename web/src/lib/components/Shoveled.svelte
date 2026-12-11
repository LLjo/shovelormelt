<script lang="ts">
	import type { Verdict } from '#lib/api.ts';
	import { cleared } from '#lib/format.ts';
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
</script>

<!-- "It's shoveled": the verdict then counts only the snow since. -->
<div class="space-y-2 text-sm">
	<div class="flex flex-wrap items-center gap-x-3 gap-y-2">
		{#if clearedText}
			<p class="text-sm font-semibold">{clearedText}</p>
			<button type="button" class="link text-sm" onclick={onundo}>Undo</button>
		{:else}
			<button type="button" class="btn btn-outline btn-sm" onclick={() => onshoveled(Date.now())}>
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
			<label class="flex flex-col gap-1">
				When did you clear it? (local time there)
				<input
					type="datetime-local"
					class="input input-sm"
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
				<p class="w-full font-semibold" role="alert">{pickError}</p>
			{/if}
		</form>
	{/if}
</div>

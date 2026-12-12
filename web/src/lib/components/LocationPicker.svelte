<script lang="ts">
	import { tick } from 'svelte';
	import { describeSearchFailure, searchCities, type Place } from '#lib/geocode.ts';
	import { locate, type LocateFailure } from '#lib/location.ts';

	let {
		place,
		busy,
		autolocate = false,
		onpick
	}: {
		place: Place | null;
		busy: boolean;
		autolocate?: boolean;
		onpick: (p: Place) => void;
	} = $props();

	const LOCATE_COPY: Record<LocateFailure, string> = {
		denied: 'Location access is off. Search for a city instead.',
		unavailable: "We couldn't find your location. Search for a city instead.",
		timeout: 'Finding your location took too long. Search for a city instead.',
		unsupported: "This browser can't share your location. Search for a city instead."
	};

	let changing = $state(false);
	let locating = $state(false);
	let locateNotice = $state<string | null>(null);
	let query = $state('');
	let searching = $state(false);
	let results = $state<Place[] | null>(null);
	let searchedFor = $state('');
	let searchError = $state<{ title: string; detail: string } | null>(null);

	let searchInput = $state<HTMLInputElement>();
	let changeButton = $state<HTMLButtonElement>();
	let searchController: AbortController | null = null;

	const expanded = $derived(place === null || changing);

	/** Drops any search in flight and every message, so none resurfaces on the next "Change". */
	function reset() {
		searchController?.abort();
		searchController = null;
		searching = false;
		results = null;
		searchError = null;
		locateNotice = null;
	}

	async function pick(p: Place) {
		changing = false;
		reset();
		onpick(p);
		// The picker collapses; keep focus on the control that replaces it.
		await tick();
		changeButton?.focus();
	}

	async function useMyLocation(auto = false) {
		locating = true;
		locateNotice = null;
		const res = await locate(typeof navigator === 'undefined' ? undefined : navigator.geolocation);
		locating = false;
		// The visitor picked a city while the prompt was open: keep their choice.
		if (auto && place !== null) return;
		if (res.ok) {
			await pick(res.place);
			return;
		}
		locateNotice = LOCATE_COPY[res.reason];
		await tick();
		searchInput?.focus();
	}

	// Asks once, when the page decides there is no saved place; never again, whatever the answer.
	let autoStarted = false;
	$effect(() => {
		if (!autolocate || autoStarted) return;
		autoStarted = true;
		void useMyLocation(true);
	});

	async function search(event: SubmitEvent) {
		event.preventDefault();
		const q = query.trim();
		reset();
		if (!q) {
			searchInput?.focus();
			return;
		}
		const controller = new AbortController();
		searchController = controller;
		searching = true;
		searchError = null;
		const res = await searchCities(q, { signal: controller.signal });
		if (controller !== searchController) return;
		searching = false;
		if (res.ok) {
			results = res.data;
			searchedFor = q;
		} else if (res.error.kind !== 'aborted') {
			results = null;
			const copy = describeSearchFailure(res.error);
			searchError = { title: copy.title, detail: copy.detail };
		}
	}

	async function change() {
		changing = true;
		await tick();
		searchInput?.focus();
	}

	async function cancel() {
		changing = false;
		reset();
		await tick();
		changeButton?.focus();
	}
</script>

{#if !expanded && place}
	<div class="card bg-base-100 shadow-sm">
		<div class="card-body flex-row items-center justify-between gap-2 px-4 py-3">
			<p class="min-w-0 truncate font-medium">
				<span class="sr-only">Location: </span>{place.name}
			</p>
			<button
				type="button"
				class="btn btn-ghost btn-sm shrink-0"
				bind:this={changeButton}
				onclick={change}
			>
				Change<span class="sr-only"> location</span>
			</button>
		</div>
	</div>
{:else}
	<section class="card bg-base-100 shadow-sm" aria-label="Choose a location">
		<div class="card-body gap-4 p-4 sm:p-6">
			{#if place === null}
				<p class="text-lg">Find out if your snow will melt before you need to shovel.</p>
			{/if}

			<div class="flex flex-wrap gap-2">
				<button
					type="button"
					class="btn btn-primary"
					disabled={locating || busy}
					onclick={() => useMyLocation()}
				>
					{#if locating}<span class="loading loading-spinner loading-sm" aria-hidden="true"
						></span>{/if}
					Use my location
				</button>
				{#if place !== null}
					<button type="button" class="btn btn-ghost" onclick={cancel}>Cancel</button>
				{/if}
			</div>

			{#if locating}
				<p role="status">Finding your location…</p>
			{/if}

			{#if locateNotice}
				<div class="alert alert-warning" role="status">
					<span>{locateNotice}</span>
				</div>
			{/if}

			<form role="search" class="flex flex-col gap-2" onsubmit={search}>
				<label for="city-search" class="font-medium">Or search for a city</label>
				<div class="join w-full">
					<input
						id="city-search"
						class="input input-bordered join-item min-w-0 flex-1"
						type="search"
						autocomplete="off"
						placeholder="e.g. Stockholm"
						bind:value={query}
						bind:this={searchInput}
					/>
					<button type="submit" class="btn join-item" disabled={searching}>
						{#if searching}<span class="loading loading-spinner loading-sm" aria-hidden="true"
							></span>{/if}
						Search
					</button>
				</div>
			</form>

			<div aria-live="polite">
				{#if searchError}
					<div class="alert alert-error" role="alert">
						<div>
							<p class="font-bold">{searchError.title}</p>
							<p>{searchError.detail}</p>
						</div>
					</div>
				{:else if results !== null && results.length === 0}
					<p>No places found for "{searchedFor}".</p>
				{:else if results !== null}
					<ul class="flex flex-col gap-1" aria-label="Search results">
						{#each results as result, i (i)}
							<li>
								<button
									type="button"
									class="btn btn-ghost h-auto min-h-10 w-full justify-start py-2 text-left font-normal"
									disabled={busy}
									onclick={() => pick(result)}
								>
									{result.name}
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
	</section>
{/if}

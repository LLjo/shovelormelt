<script lang="ts">
	import { onMount } from 'svelte';
	import { PUBLIC_API_BASE } from '$app/env/public';
	import {
		describeFailure,
		getForecast,
		getVerdict,
		type ApiFailure,
		type ApiResult,
		type Forecast,
		type Load,
		type Verdict
	} from '#lib/api.ts';
	import { AREA_DEFAULT, clampArea, loadArea, saveArea } from '#lib/area.ts';
	import LocationPicker from '#lib/components/LocationPicker.svelte';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import VerdictCard from '#lib/components/VerdictCard.svelte';
	import { formatWait, headline, offsetOf } from '#lib/format.ts';
	import type { Place } from '#lib/geocode.ts';
	import { geolocationPermission, loadPlace, savePlace, startupAction } from '#lib/location.ts';
	import { clearShoveled, loadShoveled, saveShoveled } from '#lib/shoveled.ts';
	import { pageTitle } from '#lib/title.ts';

	let place = $state<Place | null>(null);
	/** When the user cleared the snow at `place`, in UTC milliseconds. */
	let shoveledMs = $state<number | null>(null);
	let verdict = $state<Load<Verdict>>({ status: 'idle' });
	let forecast = $state<Load<Forecast>>({ status: 'idle' });
	let retryAt = $state<number | null>(null);
	let now = $state(Date.now());
	let mounted = $state(false);
	let moreOpen = $state(false);
	/** The driveway in m², one size for every place. */
	let area = $state(AREA_DEFAULT);
	/** Set on load when there is no saved place and the browser may be asked for one. */
	let autolocate = $state(false);

	let controller: AbortController | null = null;
	let ticker: ReturnType<typeof setInterval> | null = null;

	const retryIn = $derived(retryAt === null ? 0 : Math.max(0, Math.ceil((retryAt - now) / 1000)));
	const failure = $derived(verdict.status === 'error' ? describeFailure(verdict.failure) : null);
	/** The location's UTC offset, from any time the API sent; the browser's until then. */
	const offsetMinutes = $derived(
		offsetOf([
			forecast.status === 'ready' ? forecast.data.hourly_projection[0]?.time : null,
			verdict.status === 'ready' ? verdict.data.shoveled_at : null,
			verdict.status === 'ready' ? verdict.data.plan[0]?.at : null,
			verdict.status === 'ready' ? verdict.data.melt_by : null
		]) ?? -new Date().getTimezoneOffset()
	);
	const announcement = $derived.by(() => {
		if (verdict.status === 'loading') return 'Checking the forecast…';
		if (verdict.status === 'ready') {
			const h = headline(verdict.data);
			return h.detail ? `${h.title}. ${h.detail}.` : h.title;
		}
		return '';
	});

	/** `localStorage`, or null where reading it throws (site data blocked). */
	function storage(): Storage | null {
		try {
			return window.localStorage;
		} catch {
			return null;
		}
	}

	function stopTicker() {
		if (ticker !== null) clearInterval(ticker);
		ticker = null;
		retryAt = null;
	}

	/** Holds the retry buttons until `Retry-After` has passed; the later deadline wins. */
	function holdRetry(f: ApiFailure) {
		const seconds = f.kind === 'http' ? f.retryAfterSeconds : null;
		if (seconds === null || seconds <= 0) return;
		now = Date.now();
		retryAt = Math.max(retryAt ?? 0, now + seconds * 1000);
		ticker ??= setInterval(() => {
			now = Date.now();
			if (retryAt !== null && now >= retryAt) stopTicker();
		}, 1000);
	}

	function settle<T>(res: ApiResult<T>): Load<T> | null {
		if (res.ok) return { status: 'ready', data: res.data };
		if (res.error.kind === 'aborted') return null;
		// The API no longer takes the stored time (older than 72 h by its clock): drop it.
		if (res.error.kind === 'http' && res.error.code === 'invalid_shoveled_at' && place) {
			undoShoveled();
			return null;
		}
		holdRetry(res.error);
		return { status: 'error', failure: res.error };
	}

	function fetchVerdict(p: Place, c: AbortController) {
		verdict = { status: 'loading' };
		const opts = { signal: c.signal, shoveledAt: shoveledIso(), areaM2: area };
		void getVerdict(p.latitude, p.longitude, opts).then((res) => {
			if (c !== controller) return;
			verdict = settle(res) ?? verdict;
		});
	}

	function fetchForecast(p: Place, c: AbortController) {
		forecast = { status: 'loading' };
		const opts = { signal: c.signal, shoveledAt: shoveledIso(), areaM2: area };
		void getForecast(p.latitude, p.longitude, opts).then((res) => {
			if (c !== controller) return;
			forecast = settle(res) ?? forecast;
		});
	}

	function shoveledIso(): string | null {
		// To the second: `2026-12-10T07:00:00Z`.
		return shoveledMs === null
			? null
			: new Date(shoveledMs).toISOString().replace(/\.\d{3}Z$/, 'Z');
	}

	function load(p: Place) {
		place = p;
		const s = storage();
		if (s) savePlace(s, p);
		shoveledMs = s ? loadShoveled(s, p, Date.now()) : null;
		refresh(p);
	}

	/** Fetches the verdict and the forecast for `p` afresh. */
	function refresh(p: Place) {
		controller?.abort();
		const c = new AbortController();
		controller = c;
		stopTicker();
		fetchVerdict(p, c);
		fetchForecast(p, c);
	}

	function setArea(m2: number) {
		// The API takes whole m² from 5 to 2000; anything else would be a 400.
		const next = clampArea(m2);
		if (next === area) return;
		area = next;
		const s = storage();
		if (s) saveArea(s, next);
		if (place) refresh(place);
	}

	function markShoveled(utcMs: number) {
		if (!place) return;
		const s = storage();
		if (s) saveShoveled(s, place, utcMs, Date.now());
		shoveledMs = utcMs;
		refresh(place);
	}

	function undoShoveled() {
		if (!place) return;
		const s = storage();
		if (s) clearShoveled(s, place, Date.now());
		shoveledMs = null;
		refresh(place);
	}

	/** Re-fetches only what failed, so a retry spends no rate limit on what already loaded. */
	function retry() {
		if (!place || !controller) return;
		stopTicker();
		if (verdict.status === 'error') fetchVerdict(place, controller);
		if (forecast.status === 'error') fetchForecast(place, controller);
	}

	onMount(() => {
		mounted = true;
		const s = storage();
		if (s) area = loadArea(s);
		const saved = s ? loadPlace(s) : null;
		if (saved) load(saved);
		else {
			void geolocationPermission(navigator).then((permission) => {
				if (place !== null) return;
				autolocate = startupAction(null, permission) === 'locate';
			});
		}
		return () => {
			controller?.abort();
			stopTicker();
		};
	});
</script>

{#snippet verdictSkeleton()}
	<!-- Sized like VerdictCard (answer, chart, More) so nothing jumps when it lands. -->
	<div class="flex flex-col gap-4" aria-hidden="true">
		<div class="space-y-2">
			<div class="skeleton h-10 w-3/4 sm:h-12"></div>
			<div class="skeleton h-12 w-full"></div>
		</div>
		<div class="skeleton h-80 w-full"></div>
		<div class="skeleton h-14 w-full"></div>
	</div>
{/snippet}

<svelte:head>
	<title>{pageTitle()}</title>
</svelte:head>

<div class="min-h-screen bg-base-200">
	<div class="mx-auto flex min-h-screen max-w-2xl flex-col gap-4 px-4 py-6 lg:max-w-5xl">
		<header>
			<div class="flex items-center justify-between gap-2">
				<h1 class="text-2xl font-bold">Shovel or Melt</h1>
				<ThemeToggle />
			</div>
			<p class="text-sm text-base-content/80">Should you shovel, or will it melt on its own?</p>
		</header>

		<main class="flex flex-col gap-4">
			<!-- Before hydration, app.html marks <html data-place> when a place is saved, so returning
			     visitors see skeletons instead of a flash of the location picker. -->
			<div class={mounted ? '' : '[[data-place]_&]:hidden'}>
				<LocationPicker {place} {autolocate} busy={verdict.status === 'loading'} onpick={load} />
			</div>
			{#if !mounted}
				<div class="hidden flex-col gap-4 [[data-place]_&]:flex" aria-hidden="true">
					<div class="skeleton h-14 w-full"></div>
					{@render verdictSkeleton()}
				</div>
			{/if}

			<div class="sr-only" aria-live="polite" aria-atomic="true">{announcement}</div>

			<div class="flex min-h-[24rem] flex-col gap-4">
				{#if verdict.status === 'loading'}
					{@render verdictSkeleton()}
				{:else if verdict.status === 'ready'}
					<VerdictCard
						verdict={verdict.data}
						{forecast}
						{offsetMinutes}
						{area}
						{retryIn}
						onarea={setArea}
						onretry={retry}
						onshoveled={markShoveled}
						onundo={undoShoveled}
						bind:moreOpen
					/>
				{:else if verdict.status === 'error' && failure}
					<div
						class="alert alert-error flex flex-col items-start gap-3 sm:flex-row sm:items-center"
						role="alert"
					>
						<div class="flex-1">
							<p class="font-bold">{failure.title}</p>
							<p>{failure.detail}</p>
						</div>
						<!-- Keep the countdown readable: DaisyUI fades disabled buttons too far on alert-error. -->
						<button
							type="button"
							class="btn btn-sm disabled:border-error-content/40 disabled:bg-transparent disabled:text-error-content"
							disabled={retryIn > 0}
							onclick={retry}
						>
							{retryIn > 0 ? `Try again in ${formatWait(retryIn)}` : 'Try again'}
						</button>
					</div>
				{/if}
			</div>
		</main>

		<footer class="footer mt-auto footer-center gap-2 p-4 text-sm text-base-content/80">
			<nav class="flex flex-wrap justify-center gap-x-4 gap-y-2">
				<a class="link" rel="external" href="{PUBLIC_API_BASE}/docs">API docs</a>
				<a
					class="link"
					href="https://github.com/LLjo/shovelormelt/blob/main/docs/home-assistant.md"
				>
					Home Assistant guide
				</a>
				<a class="link" href="https://open-meteo.com/">Weather data by Open-Meteo.com</a>
			</nav>
		</footer>
	</div>
</div>

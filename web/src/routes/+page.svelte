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
		type Verdict
	} from '#lib/api.ts';
	import DepthChart from '#lib/components/DepthChart.svelte';
	import LocationPicker from '#lib/components/LocationPicker.svelte';
	import ThemeToggle from '#lib/components/ThemeToggle.svelte';
	import VerdictCard from '#lib/components/VerdictCard.svelte';
	import { headline } from '#lib/format.ts';
	import type { Place } from '#lib/geocode.ts';
	import { loadPlace, savePlace } from '#lib/location.ts';
	import { pageTitle } from '#lib/title.ts';

	type Load<T> =
		| { status: 'idle' }
		| { status: 'loading' }
		| { status: 'ready'; data: T }
		| { status: 'error'; failure: ApiFailure };

	let place = $state<Place | null>(null);
	let verdict = $state<Load<Verdict>>({ status: 'idle' });
	let forecast = $state<Load<Forecast>>({ status: 'idle' });
	let retryAt = $state<number | null>(null);
	let now = $state(Date.now());
	let mounted = $state(false);

	let controller: AbortController | null = null;
	let ticker: ReturnType<typeof setInterval> | null = null;

	const retryIn = $derived(retryAt === null ? 0 : Math.max(0, Math.ceil((retryAt - now) / 1000)));
	const failure = $derived(verdict.status === 'error' ? describeFailure(verdict.failure) : null);
	const announcement = $derived.by(() => {
		if (verdict.status === 'loading') return 'Checking the forecast…';
		if (verdict.status === 'ready') {
			const h = headline(verdict.data);
			return h.when ? `${h.title}. Below 1 cm by ${h.when}.` : h.title;
		}
		return '';
	});

	function stopTicker() {
		if (ticker !== null) clearInterval(ticker);
		ticker = null;
		retryAt = null;
	}

	function startTicker(seconds: number) {
		stopTicker();
		now = Date.now();
		retryAt = now + seconds * 1000;
		ticker = setInterval(() => {
			now = Date.now();
			if (retryAt !== null && now >= retryAt) stopTicker();
		}, 1000);
	}

	function settle<T>(res: ApiResult<T>): Load<T> | null {
		if (res.ok) return { status: 'ready', data: res.data };
		if (res.error.kind === 'aborted') return null;
		return { status: 'error', failure: res.error };
	}

	function load(p: Place) {
		place = p;
		savePlace(localStorage, p);
		controller?.abort();
		const c = new AbortController();
		controller = c;
		stopTicker();
		verdict = { status: 'loading' };
		forecast = { status: 'loading' };

		void getVerdict(p.latitude, p.longitude, { signal: c.signal }).then((res) => {
			const next = settle(res);
			if (next === null || c !== controller) return;
			verdict = next;
			if (next.status === 'error') {
				const seconds = describeFailure(next.failure).retryAfterSeconds;
				if (seconds !== null && seconds > 0) startTicker(seconds);
			}
		});
		void getForecast(p.latitude, p.longitude, { signal: c.signal }).then((res) => {
			const next = settle(res);
			if (next === null || c !== controller) return;
			forecast = next;
		});
	}

	function retry() {
		if (place) load(place);
	}

	onMount(() => {
		mounted = true;
		const saved = loadPlace(localStorage);
		if (saved) load(saved);
		return () => {
			controller?.abort();
			stopTicker();
		};
	});
</script>

{#snippet verdictSkeleton()}
	<!-- Sized like VerdictCard (card, stats, small print) so the chart doesn't jump when it lands. -->
	<div class="space-y-2" aria-hidden="true">
		<div class="skeleton h-72 w-full sm:h-48"></div>
		<div class="skeleton h-62 w-full sm:h-21"></div>
		<div class="h-4"></div>
	</div>
{/snippet}

<svelte:head>
	<title>{pageTitle()}</title>
</svelte:head>

<div class="min-h-screen bg-base-200">
	<div class="mx-auto flex min-h-screen max-w-2xl flex-col gap-4 px-4 py-6">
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
				<LocationPicker {place} busy={verdict.status === 'loading'} onpick={load} />
			</div>
			{#if !mounted}
				<div class="hidden flex-col gap-4 [[data-place]_&]:flex" aria-hidden="true">
					<div class="skeleton h-14 w-full"></div>
					{@render verdictSkeleton()}
					<div class="skeleton h-66 w-full sm:h-86"></div>
				</div>
			{/if}

			<div class="sr-only" aria-live="polite" aria-atomic="true">{announcement}</div>

			<div class="flex min-h-[24rem] flex-col gap-4">
				{#if verdict.status === 'loading'}
					{@render verdictSkeleton()}
				{:else if verdict.status === 'ready'}
					<VerdictCard verdict={verdict.data} />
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
							{retryIn > 0 ? `Try again in ${retryIn} s` : 'Try again'}
						</button>
					</div>
				{/if}

				{#if verdict.status === 'loading' || verdict.status === 'ready'}
					<DepthChart
						forecast={forecast.status === 'ready' ? forecast.data : null}
						meltBy={verdict.status === 'ready' ? verdict.data.melt_by : null}
						state={forecast.status === 'ready'
							? 'ready'
							: forecast.status === 'error'
								? 'error'
								: 'loading'}
					/>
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

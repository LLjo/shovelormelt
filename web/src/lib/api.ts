import { PUBLIC_API_BASE } from '$app/env/public';

// Types mirror `api/openapi.json`; `api.test.ts` keeps the key lists in sync with it.

export const VERDICT_KINDS = [
	'no_snow',
	'skip_it_melts',
	'shovel_now',
	'shovel_later',
	'shovel_twice'
] as const;
export type VerdictKind = (typeof VERDICT_KINDS)[number];

export const SNOW_CONDITIONS = ['powder', 'wet', 'slush', 'crust', 'ice'] as const;
export type SnowCondition = (typeof SNOW_CONDITIONS)[number];

export const ERROR_CODES = [
	'invalid_coordinates',
	'rate_limited',
	'upstream_unavailable',
	'upstream_invalid',
	'forecast_stale',
	'not_found',
	'method_not_allowed'
] as const;
export type ErrorCode = (typeof ERROR_CODES)[number];

/** One shovel pass. `expected_effort` is roughly minutes for a 50 m² driveway. */
export interface PlannedPass {
	at: string;
	expected_effort: number;
	depth_cm: number;
	condition: SnowCondition;
}

/** A plan that lost. An empty `plan` means leaving the snow. */
export interface Alternative {
	plan: PlannedPass[];
	expected_effort: number;
}

export interface Verdict {
	latitude: number;
	longitude: number;
	generated_at: string;
	verdict: VerdictKind;
	plan: PlannedPass[];
	snow_condition_now: SnowCondition | null;
	alternatives: Alternative[];
	melt_by: string | null;
	confidence: number;
	current_snow_cm: number;
	new_snow_next_24h_cm: number;
	reason: string;
}

export interface ProjectedHour {
	time: string;
	temperature_c: number;
	snowfall_cm: number;
	rain_mm: number;
	melt_cm: number;
	snow_depth_cm: number;
	swe_kg_m2: number;
	condition: SnowCondition | null;
	shovel_effort: number;
}

export interface Forecast {
	latitude: number;
	longitude: number;
	generated_at: string;
	hourly_projection: ProjectedHour[];
}

export const VERDICT_KEYS = [
	'latitude',
	'longitude',
	'generated_at',
	'verdict',
	'plan',
	'snow_condition_now',
	'alternatives',
	'melt_by',
	'confidence',
	'current_snow_cm',
	'new_snow_next_24h_cm',
	'reason'
] as const satisfies readonly (keyof Verdict)[];

export const PROJECTED_HOUR_KEYS = [
	'time',
	'temperature_c',
	'snowfall_cm',
	'rain_mm',
	'melt_cm',
	'snow_depth_cm',
	'swe_kg_m2',
	'condition',
	'shovel_effort'
] as const satisfies readonly (keyof ProjectedHour)[];

export const PLANNED_PASS_KEYS = [
	'at',
	'expected_effort',
	'depth_cm',
	'condition'
] as const satisfies readonly (keyof PlannedPass)[];

export const ALTERNATIVE_KEYS = [
	'plan',
	'expected_effort'
] as const satisfies readonly (keyof Alternative)[];

export const FORECAST_KEYS = [
	'latitude',
	'longitude',
	'generated_at',
	'hourly_projection'
] as const satisfies readonly (keyof Forecast)[];

export type ApiFailure =
	| {
			kind: 'http';
			status: number;
			code: ErrorCode | 'unknown';
			message: string;
			retryAfterSeconds: number | null;
	  }
	| { kind: 'network'; message: string } // fetch threw, or the 10 s timeout fired
	| { kind: 'invalid_response'; message: string } // 2xx whose body fails the guard, or non-JSON
	| { kind: 'aborted' }; // the caller's signal; the UI ignores it

export type ApiResult<T> = { ok: true; data: T } | { ok: false; error: ApiFailure };

/** The state of one request in the UI. */
export type Load<T> =
	| { status: 'idle' }
	| { status: 'loading' }
	| { status: 'ready'; data: T }
	| { status: 'error'; failure: ApiFailure };

export interface RequestOptions {
	fetch?: typeof fetch;
	signal?: AbortSignal;
	base?: string;
}

const TIMEOUT_MS = 10_000;

export function isRecord(x: unknown): x is Record<string, unknown> {
	return typeof x === 'object' && x !== null && !Array.isArray(x);
}

export function isFiniteNumber(x: unknown): x is number {
	return typeof x === 'number' && Number.isFinite(x);
}

function isVerdictKind(x: unknown): x is VerdictKind {
	return VERDICT_KINDS.some((k) => k === x);
}

function isErrorCode(x: unknown): x is ErrorCode {
	return ERROR_CODES.some((k) => k === x);
}

function isSnowCondition(x: unknown): x is SnowCondition {
	return SNOW_CONDITIONS.some((k) => k === x);
}

export function isPlannedPass(x: unknown): x is PlannedPass {
	return (
		isRecord(x) &&
		typeof x.at === 'string' &&
		isFiniteNumber(x.expected_effort) &&
		isFiniteNumber(x.depth_cm) &&
		isSnowCondition(x.condition)
	);
}

function isPlan(x: unknown): x is PlannedPass[] {
	return Array.isArray(x) && x.every(isPlannedPass);
}

export function isAlternative(x: unknown): x is Alternative {
	return isRecord(x) && isPlan(x.plan) && isFiniteNumber(x.expected_effort);
}

export function isVerdict(x: unknown): x is Verdict {
	return (
		isRecord(x) &&
		isFiniteNumber(x.latitude) &&
		isFiniteNumber(x.longitude) &&
		typeof x.generated_at === 'string' &&
		isVerdictKind(x.verdict) &&
		isPlan(x.plan) &&
		(x.snow_condition_now === null || isSnowCondition(x.snow_condition_now)) &&
		Array.isArray(x.alternatives) &&
		x.alternatives.every(isAlternative) &&
		(x.melt_by === null || typeof x.melt_by === 'string') &&
		isFiniteNumber(x.confidence) &&
		isFiniteNumber(x.current_snow_cm) &&
		isFiniteNumber(x.new_snow_next_24h_cm) &&
		typeof x.reason === 'string'
	);
}

export function isProjectedHour(x: unknown): x is ProjectedHour {
	return (
		isRecord(x) &&
		typeof x.time === 'string' &&
		isFiniteNumber(x.temperature_c) &&
		isFiniteNumber(x.snowfall_cm) &&
		isFiniteNumber(x.rain_mm) &&
		isFiniteNumber(x.melt_cm) &&
		isFiniteNumber(x.snow_depth_cm) &&
		isFiniteNumber(x.swe_kg_m2) &&
		(x.condition === null || isSnowCondition(x.condition)) &&
		isFiniteNumber(x.shovel_effort)
	);
}

export function isForecast(x: unknown): x is Forecast {
	return (
		isRecord(x) &&
		isFiniteNumber(x.latitude) &&
		isFiniteNumber(x.longitude) &&
		typeof x.generated_at === 'string' &&
		Array.isArray(x.hourly_projection) &&
		x.hourly_projection.every(isProjectedHour)
	);
}

function parseRetryAfter(value: string | null): number | null {
	if (value === null || !/^\d+$/.test(value.trim())) return null;
	return Number.parseInt(value.trim(), 10);
}

async function readJson(res: Response): Promise<{ ok: true; body: unknown } | { ok: false }> {
	try {
		const body: unknown = await res.json();
		return { ok: true, body };
	} catch {
		return { ok: false };
	}
}

/**
 * GET a JSON URL with a 10 s timeout, and map every outcome to an `ApiResult`.
 * `guard` validates a 2xx body; non-2xx bodies are read as the API's `{error, message}`.
 */
export async function getJson<T>(
	url: string,
	guard: (x: unknown) => x is T,
	opts: Omit<RequestOptions, 'base'> = {}
): Promise<ApiResult<T>> {
	const doFetch = opts.fetch ?? fetch;
	const controller = new AbortController();
	let timedOut = false;
	const timer = setTimeout(() => {
		timedOut = true;
		controller.abort();
	}, TIMEOUT_MS);
	const onAbort = () => controller.abort();
	if (opts.signal?.aborted) controller.abort();
	opts.signal?.addEventListener('abort', onAbort);

	const aborted = (): ApiResult<T> | null => {
		if (opts.signal?.aborted) return { ok: false, error: { kind: 'aborted' } };
		if (timedOut) {
			return { ok: false, error: { kind: 'network', message: 'The request timed out.' } };
		}
		return null;
	};

	try {
		let res: Response;
		try {
			res = await doFetch(url, {
				signal: controller.signal,
				headers: { accept: 'application/json' }
			});
		} catch (e) {
			return (
				aborted() ?? {
					ok: false,
					error: { kind: 'network', message: e instanceof Error ? e.message : String(e) }
				}
			);
		}

		const parsed = await readJson(res);
		const stop = aborted();
		if (stop) return stop;

		if (res.ok) {
			if (parsed.ok && guard(parsed.body)) return { ok: true, data: parsed.body };
			return {
				ok: false,
				error: { kind: 'invalid_response', message: 'The response did not match the API schema.' }
			};
		}

		let code: ErrorCode | 'unknown' = 'unknown';
		let message = `HTTP ${res.status}`;
		if (parsed.ok && isRecord(parsed.body)) {
			if (isErrorCode(parsed.body.error)) code = parsed.body.error;
			if (typeof parsed.body.message === 'string') message = parsed.body.message;
		}
		return {
			ok: false,
			error: {
				kind: 'http',
				status: res.status,
				code,
				message,
				retryAfterSeconds: parseRetryAfter(res.headers.get('retry-after'))
			}
		};
	} finally {
		clearTimeout(timer);
		opts.signal?.removeEventListener('abort', onAbort);
	}
}

function endpoint(path: string, lat: number, lon: number, base: string | undefined): string {
	return `${base ?? PUBLIC_API_BASE}${path}?lat=${lat.toFixed(2)}&lon=${lon.toFixed(2)}`;
}

export function getVerdict(
	lat: number,
	lon: number,
	opts: RequestOptions = {}
): Promise<ApiResult<Verdict>> {
	return getJson(endpoint('/v1/verdict', lat, lon, opts.base), isVerdict, opts);
}

export function getForecast(
	lat: number,
	lon: number,
	opts: RequestOptions = {}
): Promise<ApiResult<Forecast>> {
	return getJson(endpoint('/v1/forecast', lat, lon, opts.base), isForecast, opts);
}

export interface FailureCopy {
	title: string;
	detail: string;
	retryAfterSeconds: number | null;
}

/** User-facing copy for a failed request. */
export function describeFailure(f: ApiFailure): FailureCopy {
	switch (f.kind) {
		case 'network':
			return {
				title: "Can't reach Shovel or Melt",
				detail: 'Check your connection and try again.',
				retryAfterSeconds: null
			};
		case 'invalid_response':
			return {
				title: 'The forecast came back garbled',
				detail: 'Please try again in a few minutes.',
				retryAfterSeconds: null
			};
		case 'aborted':
			return { title: 'Cancelled', detail: 'The request was cancelled.', retryAfterSeconds: null };
		case 'http': {
			const retryAfterSeconds = f.retryAfterSeconds;
			if (f.status === 400) {
				return {
					title: "That location doesn't look right",
					detail: 'Try searching for a city instead.',
					retryAfterSeconds
				};
			}
			if (f.status === 429) {
				return {
					title: 'Too many requests',
					detail: 'Please wait a moment and try again.',
					retryAfterSeconds
				};
			}
			if (f.status >= 500) {
				return {
					title: 'The weather service is having trouble',
					detail: "We couldn't get a forecast we trust. Try again in a few minutes.",
					retryAfterSeconds
				};
			}
			return { title: 'Something went wrong', detail: 'Please try again.', retryAfterSeconds };
		}
	}
}

import { PUBLIC_API_BASE } from '$app/env/public';

import { AREA_DEFAULT } from './area.ts';
import {
	isErrorCode,
	isForecast,
	isRecord,
	isVerdict,
	type ErrorCode,
	type Forecast,
	type Verdict
} from './schema.ts';

// The API client. The shapes and their checks live in `schema.ts`, re-exported here.
export * from './schema.ts';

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
	/** When the user cleared the snow, as RFC 3339; the API then counts only what fell since. */
	shoveledAt?: string | null;
	/** The driveway in m²; the effort scales with it. Left out of the URL at the default, 50. */
	areaM2?: number;
}

const TIMEOUT_MS = 10_000;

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

function endpoint(path: string, lat: number, lon: number, opts: RequestOptions): string {
	let url = `${opts.base ?? PUBLIC_API_BASE}${path}?lat=${lat.toFixed(2)}&lon=${lon.toFixed(2)}`;
	if (opts.shoveledAt) url += `&shoveled_at=${encodeURIComponent(opts.shoveledAt)}`;
	if (opts.areaM2 !== undefined && opts.areaM2 !== AREA_DEFAULT) url += `&area_m2=${opts.areaM2}`;
	return url;
}

/**
 * A verdict from before `snowfall` reads as one with no spells of snow: the API deploys
 * alongside the web app, and browsers may hold an older answer for 10 minutes.
 */
function isVerdictOrOlder(x: unknown): x is Verdict {
	if (isRecord(x) && x.snowfall === undefined) x.snowfall = [];
	return isVerdict(x);
}

export function getVerdict(
	lat: number,
	lon: number,
	opts: RequestOptions = {}
): Promise<ApiResult<Verdict>> {
	return getJson(endpoint('/v1/verdict', lat, lon, opts), isVerdictOrOlder, opts);
}

export function getForecast(
	lat: number,
	lon: number,
	opts: RequestOptions = {}
): Promise<ApiResult<Forecast>> {
	return getJson(endpoint('/v1/forecast', lat, lon, opts), isForecast, opts);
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
			if (f.code === 'invalid_shoveled_at') {
				return {
					title: "That shovelling time doesn't look right",
					detail: 'Pick a time within the last 72 hours.',
					retryAfterSeconds
				};
			}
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
			if (f.code === 'daily_capacity') {
				return {
					title: "We're busy today",
					detail:
						"So many people are checking their snow that we've reached today's forecast limit. Please try again later.",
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

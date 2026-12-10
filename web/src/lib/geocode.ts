import {
	getJson,
	isFiniteNumber,
	isRecord,
	type ApiFailure,
	type ApiResult,
	type FailureCopy
} from './api.ts';

export const GEOCODING_URL = 'https://geocoding-api.open-meteo.com/v1/search';

export interface Place {
	/** Display label, e.g. "Stockholm, Stockholm County, Sweden". */
	name: string;
	latitude: number;
	longitude: number;
}

export interface SearchOptions {
	fetch?: typeof fetch;
	signal?: AbortSignal;
}

interface GeoResponse {
	results?: unknown[];
}

function isGeoResponse(x: unknown): x is GeoResponse {
	return isRecord(x) && (x.results === undefined || Array.isArray(x.results));
}

function text(x: unknown): string {
	return typeof x === 'string' ? x.trim() : '';
}

/** Joins the name parts, dropping empty parts and consecutive duplicates. */
export function placeLabel(parts: string[]): string {
	const out: string[] = [];
	for (const part of parts) {
		if (part && part !== out[out.length - 1]) out.push(part);
	}
	return out.join(', ');
}

function toPlace(x: unknown): Place | null {
	if (!isRecord(x)) return null;
	const name = text(x.name);
	if (!name || !isFiniteNumber(x.latitude) || !isFiniteNumber(x.longitude)) return null;
	return {
		name: placeLabel([name, text(x.admin1), text(x.country)]),
		latitude: x.latitude,
		longitude: x.longitude
	};
}

/** Searches Open-Meteo geocoding for up to 5 places. An empty query returns `[]` without a request. */
export async function searchCities(
	query: string,
	opts: SearchOptions = {}
): Promise<ApiResult<Place[]>> {
	const q = query.trim();
	if (!q) return { ok: true, data: [] };
	const params = new URLSearchParams({ name: q, count: '5', language: 'en', format: 'json' });
	const res = await getJson(`${GEOCODING_URL}?${params}`, isGeoResponse, opts);
	if (!res.ok) return res;
	const places: Place[] = [];
	for (const r of res.data.results ?? []) {
		const place = toPlace(r);
		if (place) places.push(place);
	}
	return { ok: true, data: places };
}

/** User-facing copy for a failed city search (Open-Meteo, not the Shovel or Melt API). */
export function describeSearchFailure(f: ApiFailure): FailureCopy {
	if (f.kind === 'network') {
		return {
			title: "Can't reach the city search",
			detail: 'Check your connection and try again.',
			retryAfterSeconds: null
		};
	}
	if (f.kind === 'http' && f.status === 429) {
		return {
			title: 'Too many searches',
			detail: 'Please wait a moment and try again.',
			retryAfterSeconds: f.retryAfterSeconds
		};
	}
	return {
		title: "City search isn't working right now",
		detail: 'Please try again in a few minutes.',
		retryAfterSeconds: null
	};
}

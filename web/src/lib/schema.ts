// The API's shapes, as `api/openapi.json` describes them, and runtime checks for them.
// `api.test.ts` keeps the key lists in sync with the OpenAPI document.

export const VERDICT_KINDS = [
	'no_snow',
	'no_need',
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
	'invalid_shoveled_at',
	'invalid_area',
	'rate_limited',
	'upstream_unavailable',
	'upstream_invalid',
	'forecast_stale',
	'daily_capacity',
	'not_found',
	'method_not_allowed'
] as const;
export type ErrorCode = (typeof ERROR_CODES)[number];

/**
 * One shovel pass. `expected_effort` is roughly minutes for the driveway in `area_m2` (50 m² by
 * default). `snow_stops`:
 * it snows until this time and stays dry for a while after ("after 15:00").
 */
export interface PlannedPass {
	at: string;
	expected_effort: number;
	depth_cm: number;
	condition: SnowCondition;
	snow_stops: boolean;
}

/** A plan that lost. An empty `plan` means leaving the snow. */
export interface Alternative {
	plan: PlannedPass[];
	expected_effort: number;
}

/**
 * A spell of snow in the forecast as is, flurries left out. `until` is null when it is still
 * snowing when the forecast ends. `depth_cm` is the snow on the ground then, if the plan is
 * followed.
 */
export interface Snowfall {
	from: string;
	until: string | null;
	snowfall_cm: number;
	depth_cm: number;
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
	/** The snow that starts falling in the next 48 h, spell by spell. */
	snowfall: Snowfall[];
	confidence: number;
	current_snow_cm: number;
	new_snow_next_24h_cm: number;
	/** The time the user cleared the snow, as the API assumed it; null when not given. */
	shoveled_at: string | null;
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
	shoveled_at: string | null;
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
	'snowfall',
	'confidence',
	'current_snow_cm',
	'new_snow_next_24h_cm',
	'shoveled_at',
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
	'condition',
	'snow_stops'
] as const satisfies readonly (keyof PlannedPass)[];

export const SNOWFALL_KEYS = [
	'from',
	'until',
	'snowfall_cm',
	'depth_cm'
] as const satisfies readonly (keyof Snowfall)[];

export const ALTERNATIVE_KEYS = [
	'plan',
	'expected_effort'
] as const satisfies readonly (keyof Alternative)[];

export const FORECAST_KEYS = [
	'latitude',
	'longitude',
	'generated_at',
	'shoveled_at',
	'hourly_projection'
] as const satisfies readonly (keyof Forecast)[];

export function isRecord(x: unknown): x is Record<string, unknown> {
	return typeof x === 'object' && x !== null && !Array.isArray(x);
}

export function isFiniteNumber(x: unknown): x is number {
	return typeof x === 'number' && Number.isFinite(x);
}

function isVerdictKind(x: unknown): x is VerdictKind {
	return VERDICT_KINDS.some((k) => k === x);
}

export function isErrorCode(x: unknown): x is ErrorCode {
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
		isSnowCondition(x.condition) &&
		typeof x.snow_stops === 'boolean'
	);
}

function isPlan(x: unknown): x is PlannedPass[] {
	return Array.isArray(x) && x.every(isPlannedPass);
}

export function isAlternative(x: unknown): x is Alternative {
	return isRecord(x) && isPlan(x.plan) && isFiniteNumber(x.expected_effort);
}

export function isSnowfall(x: unknown): x is Snowfall {
	return (
		isRecord(x) &&
		typeof x.from === 'string' &&
		(x.until === null || typeof x.until === 'string') &&
		isFiniteNumber(x.snowfall_cm) &&
		isFiniteNumber(x.depth_cm)
	);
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
		Array.isArray(x.snowfall) &&
		x.snowfall.every(isSnowfall) &&
		isFiniteNumber(x.confidence) &&
		isFiniteNumber(x.current_snow_cm) &&
		isFiniteNumber(x.new_snow_next_24h_cm) &&
		(x.shoveled_at === null || typeof x.shoveled_at === 'string') &&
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
		(x.shoveled_at === null || typeof x.shoveled_at === 'string') &&
		Array.isArray(x.hourly_projection) &&
		x.hourly_projection.every(isProjectedHour)
	);
}

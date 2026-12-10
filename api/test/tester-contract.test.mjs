// Tester on #7: the live Worker against hostile upstream answers, and every 200 against the
// openapi.json schemas. Not in `npm test`; run: node --test test/tester-contract.test.mjs
// (worker-build on PATH, as for the e2e test).

import { spawn } from 'node:child_process';
import { readFileSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import Ajv2020 from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';

const spec = JSON.parse(readFileSync(new URL('../openapi.json', import.meta.url), 'utf8'));
const fixture = JSON.parse(readFileSync(new URL('../fixtures/open-meteo-stockholm.json', import.meta.url), 'utf8'));

const ajv = new Ajv2020({ strict: false, allErrors: true });
addFormats(ajv);
ajv.addSchema({ $id: 'spec', components: spec.components });
const validate = (name) => ajv.getSchema(`spec#/components/schemas/${name}`);

/** The fixture starting 00:00 local yesterday, with `edit` applied to its hourly columns. */
function shifted(edit = () => {}, offset = fixture.utc_offset_seconds) {
	const offMs = offset * 1000;
	const local = new Date(Date.now() + offMs);
	const start = Date.UTC(local.getUTCFullYear(), local.getUTCMonth(), local.getUTCDate() - 1);
	const body = structuredClone(fixture);
	body.utc_offset_seconds = offset;
	body.hourly.time = fixture.hourly.time.map((_, i) => new Date(start + i * 3600_000).toISOString().slice(0, 16));
	edit(body.hourly);
	return body;
}
const raw = (b) => JSON.stringify(b);
let answerBody = raw(shifted());
let upstream, wrangler, base, persist, output = '';
const listen = (s) => new Promise((r) => s.listen(0, '127.0.0.1', () => r(s.address().port)));
async function freePort() {
	const s = createServer();
	const p = await listen(s);
	await new Promise((r) => s.close(r));
	return p;
}

before(async () => {
	upstream = createServer((req, res) => {
		res.writeHead(200, { 'content-type': 'application/json' });
		res.end(answerBody);
	});
	const up = await listen(upstream);
	const port = await freePort();
	persist = mkdtempSync(join(tmpdir(), 'tester7-'));
	wrangler = spawn('npx', ['wrangler', 'dev', '--ip', '127.0.0.1', '--port', String(port), '--inspector-port', String(await freePort()),
		'--persist-to', persist, '--show-interactive-dev-session=false', '--var', `OPEN_METEO_URL:http://127.0.0.1:${up}/v1/forecast`],
		{ cwd: new URL('..', import.meta.url), stdio: ['ignore', 'pipe', 'pipe'], detached: true });
	wrangler.stdout.on('data', (d) => (output += d));
	wrangler.stderr.on('data', (d) => (output += d));
	base = `http://127.0.0.1:${port}`;
	const deadline = Date.now() + 240_000;
	for (;;) {
		try { if ((await fetch(`${base}/health`)).ok) break; } catch {}
		if (wrangler.exitCode !== null || Date.now() > deadline) throw new Error(`wrangler did not start:\n${output}`);
		await new Promise((r) => setTimeout(r, 500));
	}
});
after(() => {
	if (wrangler && wrangler.exitCode === null) process.kill(-wrangler.pid, 'SIGTERM');
	upstream?.close();
	if (persist) rmSync(persist, { recursive: true, force: true });
});

let n = 0;
/** A fresh location each time, so the cache never answers. */
async function ask(body, path = 'verdict') {
	answerBody = typeof body === 'string' ? body : raw(body);
	n += 1;
	const res = await fetch(`${base}/v1/${path}?lat=${(20 + n * 0.37).toFixed(2)}&lon=${(30 + n * 0.51).toFixed(2)}`);
	const text = await res.text();
	let json;
	try { json = JSON.parse(text); } catch { json = null; }
	return { status: res.status, json, text, headers: res.headers };
}
function conforms(name, value) {
	const v = validate(name);
	assert.ok(v(value), JSON.stringify(v.errors, null, 1));
}

test('the fixture verdict and forecast conform to openapi.json', async () => {
	const v = await ask(shifted());
	assert.equal(v.status, 200, v.text);
	conforms('Verdict', v.json);
	const f = await ask(shifted(), 'forecast');
	assert.equal(f.status, 200);
	conforms('Forecast', f.json);
	for (const p of f.json.hourly_projection) conforms('ProjectedHour', p);
});

test('hostile but valid upstream answers still conform, or fail with a JSON error', async () => {
	const cases = {
		'1e6 cm snowfall': (h) => (h.snowfall = h.snowfall.map((x) => (x === null ? x : 1e6))),
		'-90 C': (h) => (h.temperature_2m = h.temperature_2m.map((x) => (x === null ? x : -90))),
		'+60 C': (h) => (h.temperature_2m = h.temperature_2m.map((x) => (x === null ? x : 60))),
		'all depth null': (h) => (h.snow_depth = h.snow_depth.map(() => null)),
		'depth 1e5 m': (h) => (h.snow_depth = h.snow_depth.map(() => 1e5)),
		'negative everything': (h) => {
			h.snowfall = h.snowfall.map((x) => (x === null ? x : -3));
			h.rain = h.rain.map((x) => (x === null ? x : -3));
			h.shortwave_radiation = h.shortwave_radiation.map((x) => (x === null ? x : -300));
		},
		'wind null': (h) => (h.wind_speed_10m = h.wind_speed_10m.map(() => null)),
		'duplicate hours': (h) => { for (const k of Object.keys(h)) h[k] = h[k].flatMap((x, i) => (i === 60 ? [x, x] : [x])); },
	};
	for (const [name, edit] of Object.entries(cases)) {
		const r = await ask(shifted(edit));
		assert.ok(r.json, `${name}: not JSON (${r.status}) ${r.text.slice(0, 200)}`);
		if (r.status === 200) conforms('Verdict', r.json);
		else { assert.ok([502, 503].includes(r.status), `${name}: ${r.status} ${r.text}`); conforms('Error', r.json); }
		console.log(`${name}: ${r.status} ${r.json.verdict ?? r.json.error}`);
	}
});

test('non-finite and malformed upstream answers are 502, never a verdict', async () => {
	const withToken = (tok) => raw(shifted()).replace('"temperature_2m":[', `"temperature_2m":[${tok},`);
	const cases = {
		'NaN token': withToken('NaN'),
		'Infinity token': withToken('Infinity'),
		'1e999': withToken('1e999'),
		'-1e999': withToken('-1e999'),
		'string temperature': withToken('"cold"'),
		'empty hourly': raw({ ...shifted(), hourly: { time: [], temperature_2m: [], precipitation: [], rain: [], snowfall: [], snow_depth: [], shortwave_radiation: [], wind_speed_10m: [], dew_point_2m: [] } }),
		'no hourly': raw({ utc_offset_seconds: 0 }),
		'ragged columns': raw(shifted((h) => h.rain.pop())),
		'bad time': raw(shifted((h) => (h.time[3] = 'soon'))),
		'empty body': '',
		'array': '[]',
		'null': 'null',
	};
	for (const [name, body] of Object.entries(cases)) {
		const r = await ask(body);
		console.log(`${name}: ${r.status} ${r.json?.error ?? r.json?.verdict}`);
		assert.ok([502, 503].includes(r.status), `${name}: ${r.status} ${r.text.slice(0, 200)}`);
		conforms('Error', r.json);
	}
});

test('absurd utc_offset_seconds', async () => {
	for (const off of [86400, 2147483647, -2147483648, 90000]) {
		const r = await ask(shifted(() => {}, off));
		console.log(`offset ${off}: ${r.status} ${r.json?.error ?? r.json?.verdict}`);
		assert.ok(r.json && [200, 502, 503].includes(r.status), `offset ${off}: ${r.status} ${r.text.slice(0, 200)}`);
	}
});

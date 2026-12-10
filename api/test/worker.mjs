// Starts the API under `wrangler dev` with a mock Open-Meteo serving the Stockholm fixture.
// Shared by the end-to-end test files; they run one at a time (`--test-concurrency=1` in
// package.json), since each `wrangler dev` builds into the same `build/`.

import { spawn } from 'node:child_process';
import { readFileSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const fixture = JSON.parse(
	readFileSync(new URL('../fixtures/open-meteo-stockholm.json', import.meta.url), 'utf8')
);

/** The fixture, moved so that it starts at 00:00 local `daysAgo` days ago. */
function shiftedFixture(daysAgo) {
	const offsetMs = fixture.utc_offset_seconds * 1000;
	const local = new Date(Date.now() + offsetMs);
	const start = Date.UTC(local.getUTCFullYear(), local.getUTCMonth(), local.getUTCDate() - daysAgo);
	const time = fixture.hourly.time.map((_, i) =>
		new Date(start + i * 3600_000).toISOString().slice(0, 16)
	);
	return { ...fixture, hourly: { ...fixture.hourly, time } };
}

function listen(server) {
	return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server.address().port)));
}

/** A port that was free a moment ago. */
async function freePort() {
	const server = createServer();
	const port = await listen(server);
	await new Promise((resolve) => server.close(resolve));
	return port;
}

/** What the mock Open-Meteo answers. */
const answers = {
	// Like a live response: from yesterday 00:00 local.
	good: () => [200, JSON.stringify(shiftedFixture(1))],
	// Ended a week ago.
	stale: () => [200, JSON.stringify(shiftedFixture(10))],
	garbage: () => [200, '<html>'],
	down: () => [500, 'oops']
};

/**
 * Starts the mock upstream and `wrangler dev`, with `vars` passed as `--var NAME:value`.
 * `upstream.answer` picks one of `answers`; `upstream.calls` lists the URLs it was asked for.
 */
export async function startWorker(vars = {}) {
	const upstream = { answer: 'good', calls: [] };
	const server = createServer((req, res) => {
		upstream.calls.push(req.url);
		const [status, body] = answers[upstream.answer]();
		res.writeHead(status, { 'content-type': 'application/json' });
		res.end(body);
	});
	const upstreamPort = await listen(server);
	const port = await freePort();
	const inspectorPort = await freePort();
	const persistDir = mkdtempSync(join(tmpdir(), 'shovelormelt-e2e-'));
	const allVars = { OPEN_METEO_URL: `http://127.0.0.1:${upstreamPort}/v1/forecast`, ...vars };
	const wrangler = spawn(
		'npx',
		[
			'wrangler',
			'dev',
			'--ip',
			'127.0.0.1',
			'--port',
			String(port),
			'--inspector-port',
			String(inspectorPort),
			'--persist-to',
			persistDir,
			'--show-interactive-dev-session=false',
			...Object.entries(allVars).flatMap(([name, value]) => ['--var', `${name}:${value}`])
		],
		{ cwd: new URL('..', import.meta.url), stdio: ['ignore', 'pipe', 'pipe'], detached: true }
	);
	let output = '';
	wrangler.stdout.on('data', (d) => (output += d));
	wrangler.stderr.on('data', (d) => (output += d));
	const base = `http://127.0.0.1:${port}`;

	const stop = () => {
		if (wrangler.exitCode === null) process.kill(-wrangler.pid, 'SIGTERM');
		server.close();
		rmSync(persistDir, { recursive: true, force: true });
	};

	const deadline = Date.now() + 240_000;
	for (;;) {
		try {
			if ((await fetch(`${base}/health`)).ok) break;
		} catch {
			// not up yet
		}
		if (wrangler.exitCode !== null || Date.now() > deadline) {
			stop();
			throw new Error(`wrangler dev did not start:\n${output}`);
		}
		await new Promise((resolve) => setTimeout(resolve, 500));
	}
	return { base, upstream, output: () => output, stop };
}

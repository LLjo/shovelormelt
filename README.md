# shovelormelt

Shovel or let it melt? Web app + public API telling you if your snow will melt before you need to shovel.

## Layout

- `api/`: Rust Cloudflare Worker ([workers-rs](https://github.com/cloudflare/workers-rs)). `GET /health` returns `{"ok":true}`.
  - `api/src/engine.rs`: pure melt engine, forecast -> "shovel or melt" verdict ([docs/engine.md](docs/engine.md)); `api/src/weather.rs`: Open-Meteo client.
- `web/`: SvelteKit (Svelte 5, TypeScript strict) + Tailwind + DaisyUI, built for Cloudflare with `adapter-cloudflare`.

## Prerequisites

- Rust (stable) with the wasm target: `rustup target add wasm32-unknown-unknown`
- `cargo install worker-build`
- Node.js 22+ and npm
- A C linker (`cc`) for native `cargo test` / `cargo clippy`

## Run the API

```sh
cd api
npm install
npx wrangler dev   # builds with worker-build, serves on :8787
curl localhost:8787/health   # {"ok":true}
```

Checks:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
worker-build --release
```

## Run the web app

```sh
cd web
npm ci
npm run dev     # http://localhost:5173
```

Checks:

```sh
npm run lint    # prettier + eslint
npm run check   # svelte-check, TypeScript strict
npm test        # vitest
npm run build
```

Imports from `src/lib` use the SvelteKit 3 subpath import `#lib/...` with the file extension, e.g. `import { pageTitle } from '#lib/title.ts'`.

## CI

`.github/workflows/ci.yml` runs on every push and pull request: the API job runs fmt, clippy, test and `worker-build`; the web job runs lint, check, test and build. There is no deploy step.

# Deploying to Cloudflare

Both halves run as Cloudflare Workers in account `acea55515c8762fc03a4e92d1d737c9f`; the zone `shovelormelt.com` is in the same account.

| Worker                      | Config                           | Where it is served                              |
| --------------------------- | -------------------------------- | ----------------------------------------------- |
| `shovelormelt-api`          | `api/wrangler.toml`              | `https://api.shovelormelt.com` (custom domain)  |
| `shovelormelt-web`          | `web/wrangler.deploy.toml`       | `https://shovelormelt.com` (custom domain)      |
| `shovelormelt-www-redirect` | `web/www-redirect/wrangler.toml` | `https://www.shovelormelt.com`, 308 to the apex |

Custom domains (`custom_domain = true`) make wrangler create the DNS record and certificate, so no manual DNS setup is needed. The API relies on the Workers Cache API, which only works on a custom domain, not on `*.workers.dev`. The API also has one Durable Object class, `UpstreamBudget` (the daily cap below), created by the `[[migrations]]` entry in `api/wrangler.toml` on the first deploy. No KV, D1 or Pages is used.

`web/wrangler.deploy.toml` is not called `wrangler.toml` on purpose: the SvelteKit Cloudflare adapter builds with `@cloudflare/vite-plugin`, which refuses to build when it finds a `wrangler.toml`. The adapter writes the Worker and its static assets to `web/.cloudflare/output/v1/workers/default/`, Wrangler refuses to deploy while `.cloudflare/` exists (it wants the `cf` CLI), so `npm run stage-deploy` moves the Worker and assets to `web/.deploy/` first, and `wrangler.deploy.toml` points there.

## Rate limit

`/v1/*` is limited to 20 requests per 60 seconds per IP (`[[ratelimits]]` in `api/wrangler.toml`, mirrored by `RATE_LIMIT_PER_MINUTE` in `api/src/api.rs`; a test keeps them equal). Cloudflare's limiter is per location and eventually consistent, so it will not trip at exactly the 21st request: a burst can get a few more through, and a client spread over several locations has a separate count in each.

## Daily cap on Open-Meteo calls

The API calls Open-Meteo at most `UPSTREAM_DAILY_CAP` times per UTC day (cache misses only), counted by the `UpstreamBudget` Durable Object (see `api/README.md`). Production's cap is 8000 and the preview Worker's is 1000, so together they stay under Open-Meteo's free 10,000 a day. Past the cap, a location is answered from a cached copy up to 6 hours old (`X-Cache: STALE`) or with a 503 `daily_capacity` until 00:00 UTC; the web app then says it is busy today. The Worker logs `Open-Meteo calls today passed 80% of the daily cap` once a day when it gets close.

To change the cap, edit `UPSTREAM_DAILY_CAP` under `[vars]` (or `[env.preview.vars]`) in `api/wrangler.toml` and deploy. For a one-off change without a deploy, set the variable in the dashboard (Workers, `shovelormelt-api`, Settings, Variables); the next deploy resets it to the value in `wrangler.toml`. Locally: `npx wrangler dev --var UPSTREAM_DAILY_CAP:3`.

The deploy token's Workers Scripts: Edit scope covers the Durable Object and its migrations. A new migration needs a new `tag`; never edit one that has been deployed.

## HTTPS only

Plain-HTTP requests are redirected with a 301 (path and query kept) by the Workers themselves: `shovelormelt-api` (`https_redirect` in `api/src/lib.rs`), `shovelormelt-web` (`web/worker-entry.js`, which wraps the SvelteKit Worker and runs first for assets too, `run_worker_first = true`) and the www redirect Worker. They act only when Cloudflare's `CF-Visitor` header says the client used http, so `wrangler dev` is unaffected. The API token cannot change zone settings, so also turn on SSL/TLS, Edge Certificates, Always Use HTTPS in the dashboard; that redirects before a Worker runs.

## How deploys happen

`.github/workflows/deploy.yml`:

- Push to `main`, or a manual run (`gh workflow run deploy.yml --ref <branch>`): runs `ci.yml` (fmt, clippy, tests, e2e, lint, check, build), then deploys the API (`wrangler deploy` in `api/`, which runs `worker-build --release`) and the web app plus the www redirect in parallel. A manual run deploys that ref to production, so use it for a branch only when you mean it.
- Pull request from this repository: `wrangler deploy --env preview` uploads `shovelormelt-api-preview` on workers.dev. Forks get no secrets and no preview. The preview has no custom domain, so its forecast cache does not work.

The web build inlines `PUBLIC_API_BASE=https://api.shovelormelt.com` (the default; the workflow sets it explicitly).

## Credentials

Two GitHub Actions secrets on `LLjo/shovelormelt`, set with `gh secret set <NAME> -R LLjo/shovelormelt` (value from stdin, never in a file or on a command line):

- `CLOUDFLARE_ACCOUNT_ID`: the account id above.
- `CLOUDFLARE_API_TOKEN`: an API token created from the "Edit Cloudflare Workers" template, plus Zone, DNS, Edit on the zone `shovelormelt.com`. Needed scopes: Account / Workers Scripts: Edit, Zone / Workers Routes: Edit, Zone / Zone: Read, Zone / DNS: Edit. Restrict it to the one account and the one zone. The account id is pinned in each wrangler config because the token can see zones in another account.

Rotate the token in the Cloudflare dashboard (My Profile, API Tokens) and re-run `gh secret set CLOUDFLARE_API_TOKEN`. Nothing else changes.

## Checks

```sh
curl -sI https://shovelormelt.com                                        # 200
curl -sI https://www.shovelormelt.com                                    # 308 to https://shovelormelt.com/
curl -s 'https://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07' | jq .verdict
curl -sI 'https://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07' | grep -i x-cache   # HIT on the second call
```

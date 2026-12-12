# Issue #22: Home Assistant integration installable via HACS

## Plan

- Root: `hacs.json` (`name`, `render_readme`, `homeassistant: 2025.1.0`), `pyproject.toml` (pytest
  config only: `asyncio_mode = auto`, `testpaths`), `requirements_test.txt` (pins
  `pytest-homeassistant-custom-component`; HA 2026.10 needs Python 3.14).
- `custom_components/shovelormelt/`:
  - `manifest.json`: domain, name, codeowners `@LLjo`, `config_flow`, documentation, issue_tracker,
    `integration_type: service`, `iot_class: cloud_polling`, `requirements: []`, version `0.1.0`.
  - `const.py`: domain, URL, defaults (area 50, 5..2000 m²), 30 min interval, attribution.
  - `api.py`: one `async_get_verdict(session, lat, lon, area_m2)` that maps answers to exceptions
    (`ShovelOrMeltRateLimited(retry_after)`, `ShovelOrMeltInvalid(code)` for 400,
    `ShovelOrMeltConnectionError`) and parses the body into a `Verdict` dataclass. Shared by the
    config flow (validation) and the coordinator. Coordinates go rounded to 2 decimals, `area_m2` as
    a whole number.
  - `coordinator.py`: `DataUpdateCoordinator[Verdict]`, 30 min, `async_get_clientsession`. Errors ->
    `UpdateFailed`; a 429 also sets a "blocked until" from `Retry-After` (default 60 s), and a refresh
    before then fails without a request.
  - `config_flow.py`: user step with name (default `hass.config.location_name`), latitude/longitude
    (default home, number selectors with range), area (default 50). Validates by calling the API once
    (errors `cannot_connect`, `invalid_location`, `invalid_area`, `rate_limited`). unique_id =
    `f"{lat:.2f}_{lon:.2f}"`, abort `already_configured`. Options flow: latitude, longitude, area;
    same validation, duplicate check against other entries, updates the unique_id; reload on change.
  - `__init__.py`: `entry.runtime_data = coordinator`, first refresh, forward `sensor`, `binary_sensor`.
  - `entity.py`: base `CoordinatorEntity` with `has_entity_name`, device "Shovel or Melt <name>"
    (service device), attribution "Weather data by Open-Meteo".
  - `sensor.py`: verdict (enum, attrs reason/plan/melt_by/confidence), next shovel time (timestamp,
    `None` with an empty plan), snow on the ground (cm, distance), new snow next 24 h (cm,
    precipitation), confidence (%).
  - `binary_sensor.py`: "Shovel needed", on when a pass is at or before now + 12 h.
  - `strings.json` + `translations/en.json`: flow, options, errors, entity names, verdict states.
- `tests/components/shovelormelt/`: conftest (custom integrations, fixture response, aioclient_mock),
  `test_config_flow.py` (defaults, create, duplicate, each error, options + duplicate),
  `test_coordinator.py` (setup ok, 5xx -> retry, 429 + Retry-After respected, bad body),
  `test_sensor.py` (states from the fixture at a frozen time, empty plan, device).
- CI: `.github/workflows/home-assistant.yml` "HACS/hassfest": hassfest, `hacs/action` (category
  integration, ignore `brands`), pytest on Python 3.14.
- Docs: `docs/home-assistant.md` leads with the HACS install (My HA badge), entities, the
  notification automation on the timestamp sensor; the REST config stays as "Without HACS". README
  gets a short HACS section; next steps: HACS default store, home-assistant/brands.

## Open

- HACS validation checks the GitHub repo has topics; it has none. Adding them is a repo setting
  (human). Until then the `topics` check fails unless ignored.

## Done

- As planned. The lead keeps the HACS `topics` check on: the "HACS validation" job stays red until
  the repository has GitHub topics (a repo setting for the human).
- Options flow: the new unique_id and the options are saved in one `async_update_entry`; a separate
  unique_id update first reloaded the entry with the old options (a test caught the extra request).
- Schemas use voluptuous, not probatio (which HA 2026.10 moved to and types against), so the
  integration still loads on the minimum version, 2025.1. HA accepts both at runtime; mypy on 2026.10
  flags `add_suggested_values_to_schema` only. A test posts the flow over HTTP to check the form
  serializes for the frontend.
- Checked: `pytest tests/components/shovelormelt` (31 pass, HA 2026.10.4, Python 3.14); hassfest at
  the 2026.10.4 tag (`python -m script.hassfest --action validate --integration-path …`): 0 invalid;
  a real HA 2026.10.4 with the frontend, onboarded, integration added through the UI against the live
  API: one device "Shovel or Melt Home" with 6 entities and sensible states; the options flow with
  200 m² changed the plan.
- Not done: the HACS action cannot run locally (Docker); a local `brand/` icon (HA shows "icon not
  available" until home-assistant/brands has it).

## Fix round 1 (tester)

- Retry-After is capped at a day (the API's longest real wait, `daily_capacity` until 00:00 UTC): a
  huge value raised OverflowError in the coordinator, or silenced polling for years.
- `parse_verdict` refuses non-finite or non-number numbers (aiohttp's `json.loads` accepts NaN and
  Infinity), times without a UTC offset or that do not parse (`melt_by` included), and a reason that
  is not text. The parsed pass times are kept on `Verdict.passes`, not parsed again per state write.
- Tests: `test_api.py`, `test_retry_after_is_capped_at_a_day`, `test_malformed_body_fails_the_poll`
  (50 pass).

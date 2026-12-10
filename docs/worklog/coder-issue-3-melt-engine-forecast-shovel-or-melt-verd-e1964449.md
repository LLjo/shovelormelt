# Issue #3: melt engine (worklog)

## Plan

Files:
- `api/src/weather.rs`: Open-Meteo URL builder, pure `parse_forecast(json)` into `Forecast`, thin async `fetch_forecast` over `worker::Fetch`.
- `api/src/engine.rs`: pure `assess(&Forecast, now: DateTime<Utc>) -> Verdict`. No I/O, no clock.
- `api/src/lib.rs`: `pub mod engine; pub mod weather;` (no routes, out of scope).
- `api/Cargo.toml`: add `serde` (derive) and `chrono` (no default features, `serde`), both already in the lockfile via `worker`.
- `docs/engine.md`: constants, model and verdict rules.

Model: hourly projection from the current snow depth: `depth += snowfall - melt`, where melt = degree-hours x DDF + absorbed shortwave (energy balance with snow albedo) + rain-on-snow bonus. The snow is "clear" below 1 cm.
`melt_by` = first hour in the 48 h horizon after which the projected depth stays below 1 cm. `no_snow` if it is below 1 cm for the whole horizon. `melt_tonight` if melt_by is by tomorrow morning (the later of the next 09:00 local and now + 12 h). `melt_soon` if within 48 h. Otherwise `shovel`.
Times: the forecast keeps Open-Meteo's local wall-clock hours plus `utc_offset_seconds`; `now` is injected as UTC; `melt_by` is returned with the location's offset.

Tests: engine fixtures built in code (steady freeze, +5 °C and rain overnight, day-2 thaw, no snow, heavy snowfall then thaw both ways, missing depth, `now` injection); weather parsing from a small Open-Meteo JSON fixture.

Unsure: the constants are literature-ballpark, not calibrated against observations.

## Local build note

No C toolchain on this box: `cargo test` needs a `cc`. Shims in `/tmp/issue3-shims` wrap `/tmp/zig/zig-linux-x86_64-0.13.0/zig cc|ar|ranlib`; put them first on `PATH`.

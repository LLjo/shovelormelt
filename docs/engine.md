# Melt engine

`api/src/engine.rs` answers one question for a location: do I need to shovel, or will the snow melt soon? Its input is an hourly Open-Meteo forecast (`api/src/weather.rs`) and the current time, passed in by the caller. It makes no network calls and never reads a clock, so the same inputs always produce the same verdict.

```rust
pub fn assess(forecast: &Forecast, now: DateTime<Utc>) -> Verdict
pub fn check_usable(forecast: &Forecast, now: DateTime<Utc>) -> Result<(), Unusable>
```

`assess` trusts its input. Given NaN values or a forecast that ends before `now`, it still answers, and confidently. Callers run `check_usable` first: the API answers 502 for `Unusable::NonFinite` and 503 for `Unusable::NoFutureHours`.

## Input

`weather::forecast_url(lat, lon)` requests the hourly variables `temperature_2m, precipitation, rain, snowfall, snow_depth, shortwave_radiation, wind_speed_10m, dew_point_2m` with `past_days=1`, `forecast_days=3` and `timezone=auto`. `weather::parse_forecast` turns the response into a `Forecast`:

- Times stay in the location's local wall-clock time. `utc_offset_seconds` is kept alongside them.
- `snow_depth` is converted from metres to cm. `snowfall` is already in cm.
- An hour with no temperature is dropped. A missing sum (rain, snowfall, radiation) counts as 0.

In Open-Meteo, an hour's sums and its radiation cover the hour that *ends* at its timestamp. Temperature and snow depth are values *at* the timestamp.

## Model

1. **Start.** `now` is converted to local time and rounded down to the hour (`start`). The starting depth is the latest reported `snow_depth` at or before `start`. If no depth is reported, the engine assumes bare ground and lowers its confidence.
2. **Project.** For each forecast hour after `start`:
   `depth = max(0, depth + snowfall - melt)`
   Here `melt` is the sum of three drivers, each in cm of snow depth:
   - **Warmth (degree-hours):** `DEGREE_HOUR_FACTOR_CM x max(T, 0)`.
   - **Sun:** absorbed shortwave energy divided by the latent heat of fusion, converted from melted water to snow depth. It only counts when `T > SOLAR_MIN_TEMP_C`.
   - **Rain on snow:** `RAIN_MELT_CM_PER_MM x rain_mm`, only when `T > 0`.
3. **Decide** over the next `HORIZON_HOURS` hours (the projection itself runs to the end of the forecast):
   - `no_snow`: the depth is below `CLEAR_DEPTH_CM` now and stays below it for the whole horizon. A light dusting that never reaches 1 cm also counts as `no_snow`.
   - `melt_by` is the first hour after which the depth stays below `CLEAR_DEPTH_CM` until the end of the horizon. If the snow melts and then a fresh snowfall brings it back over the threshold, that early dip does not count as a melt.
   - `melt_tonight`: `melt_by` is no later than the end of "tonight". Tonight ends at the later of the next `MORNING_HOUR`:00 local and `now + TONIGHT_MIN_HOURS`. So "gone by tomorrow morning" includes snow that is gone this afternoon.
   - `melt_soon`: `melt_by` is within the horizon.
   - `shovel`: the depth is still at or above the threshold at the end of the horizon.

Snow that is still falling is part of the projection. Bare ground followed by 6 cm tonight and a warm day tomorrow gives `melt_soon`, with `melt_by` set after the snowfall. Heavy snowfall followed by a mild thaw gives `shovel`.

## Constants

| Constant | Value | Why |
| --- | --- | --- |
| `CLEAR_DEPTH_CM` | 1.0 cm | Below this, a path is walkable without shovelling. |
| `HORIZON_HOURS` | 48 h | "Soon" means within two days. Beyond that the forecast is too uncertain to wait on. |
| `DEGREE_HOUR_FACTOR_CM` | 0.15 cm/(°C·h) | Equals 3.6 cm of depth per degree-day. Published degree-day factors for snow are roughly 2–6 mm of water per °C per day. At density 300 kg/m³ that is about 0.7–2 cm of depth. Thin snow on pavement and roofs melts faster than a deep pack, so this sits above the textbook range. |
| `SNOW_ALBEDO` | 0.8 | Older snow reflects 0.6–0.8 of incoming sunlight and fresh snow up to 0.9. 0.8 is a middle value. |
| `SNOW_DENSITY_KG_M3` | 300 kg/m³ | Settled snow, a few days old. Used to turn melted water into snow depth. |
| `LATENT_HEAT_FUSION_J_KG` | 334,000 J/kg | Physical constant. |
| `SOLAR_MIN_TEMP_C` | −2 °C | In colder air, sunshine first warms the snowpack ("cold content") and melts nothing. |
| `RAIN_MELT_CM_PER_MM` | 0.1 cm/mm | The heat carried by rain alone is small (about 0.02 cm per mm at +5 °C). This empirical bonus covers the compaction and the warm, humid air that usually come with rain. |
| `MORNING_HOUR`, `TONIGHT_MIN_HOURS` | 09:00, 12 h | Define "tonight" (see above). |

At 400 W/m² of sunshine, 20 % is absorbed. One hour of that melts about 0.29 cm of snow.

## Confidence

`confidence` is a number from 0 to 1, built from three factors:

- **Decisiveness.** Let `ratio` be the horizon's total melt potential divided by the snow to remove (current depth plus snowfall in the horizon).
  - For a melt verdict: `0.55 + 0.4 x clamp(ratio - 1, 0, 1)`. Having twice the melt needed is a comfortable margin.
  - For `shovel`: `0.55 + 0.4 x clamp(1 - ratio, 0, 1)`. No melt at all gives 0.95.
  - For `no_snow`: `0.95 - 0.35 x (peak depth / 1 cm)`.
- **Coverage.** A `shovel` or `no_snow` verdict needs the whole horizon. With fewer forecast hours, it is scaled down to as low as 0.5.
- **Data.** A missing snow depth multiplies the confidence by 0.7.

A melt verdict is also scaled by lead time. It loses up to a quarter of its confidence when `melt_by` is at the edge of the horizon.

## Output

`Verdict` serializes to JSON like this:

```json
{
  "verdict": "melt_tonight",
  "melt_by": "2026-12-10T23:00:00+01:00",
  "confidence": 0.93,
  "current_snow_cm": 5.0,
  "new_snow_next_24h_cm": 0.0,
  "reason": "5 cm on the ground. Temperatures up to +5 °C and 8 mm of rain should melt it below 1 cm by Thu 23:00.",
  "hourly_projection": [
    { "time": "2026-12-10T19:00:00+01:00", "temperature_c": 5.0, "snowfall_cm": 0.0, "rain_mm": 1.5, "melt_cm": 0.9, "snow_depth_cm": 4.1 }
  ]
}
```

All times carry the location's UTC offset.

## Known limits

- Wind and dew point are fetched but not used yet. Wind-driven heat and condensation on mild, humid days would speed up melting.
- The engine does not model cold content (a snowpack that is well below 0 °C must warm up before it melts), refreezing, or compaction.
- The constants have not been calibrated against observations. Treat them as reasonable estimates, and tune them using real outcomes.

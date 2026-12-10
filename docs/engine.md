# Engine: snowpack and shovel planner

`api/src/engine.rs` answers one question for a location: when should I shovel, if at all? It simulates the snow on the ground hour by hour, prices every shovelling plan by the effort it takes, and picks the cheapest. That plan may be "don't shovel": the snow melts. The label, the times, the alternatives and the sentence in `reason` all follow from that plan. There is no rule per scenario.

```rust
pub fn assess(forecast: &Forecast, now: DateTime<Utc>) -> Verdict
pub fn assess_with(forecast: &Forecast, now: DateTime<Utc>, prefs: &Preferences) -> Verdict
pub fn check_usable(forecast: &Forecast, now: DateTime<Utc>) -> Result<(), Unusable>
```

The engine is pure. It makes no network calls and never reads a clock: the caller passes `now`, so the same inputs always give the same verdict.

`assess` trusts its input. Given NaN values or a forecast that ends before `now`, it still answers, and confidently. Callers run `check_usable` first: the API answers 502 for `Unusable::NonFinite` and 503 for `Unusable::NoFutureHours`.

`assess_with` takes `Preferences`:

- `shoveled_at`: the user cleared the snow at this time (the API's `shoveled_at`). See "The pack now" below.
- `clear_by` ("the driveway must be clear by 07:30 every day"), a hook for later. The API never sets it, and there is no UI for it.

## Input

`weather::forecast_url(lat, lon)` requests the hourly variables `temperature_2m, precipitation, rain, snowfall, snow_depth, shortwave_radiation, wind_speed_10m, dew_point_2m` with `past_days=3`, `forecast_days=3` and `timezone=auto`. Three past days let a user say they shovelled up to 72 hours ago. `weather::parse_forecast` turns the response into a `Forecast`:

- Times stay in the location's local wall-clock time. `utc_offset_seconds` is kept alongside them.
- `snow_depth` is converted from metres to cm. `snowfall` is already in cm.
- An hour with no temperature is dropped. A missing sum (rain, snowfall, radiation) counts as 0. Missing wind counts as 3 m/s.

In Open-Meteo, an hour's sums and its radiation cover the hour that *ends* at its timestamp. Temperature and snow depth are values *at* the timestamp.

`now` is converted to local time and rounded down to the hour. That hour is **state 0**. State *k* is the end of the *k*-th forecast hour after it. The **window** is the states up to 48 hours ahead (`HORIZON_HOURS`). Shovel passes are planned in the window. The forecast's hours after the window (the **tail**, up to a day with `forecast_days=3`) decide what the snow still on the ground at the end of the window costs. The projection runs to the end of the forecast.

## How it fits together

1. **The pack now** (`engine/inputs.rs`). The depth reported at midnight at the start of yesterday (or at the forecast's first hour, if that is later) becomes settled snow. The simulation runs it through the past hours' weather, so a thaw yesterday shows up as wet snow or crust today. Then it is matched to the depth reported now. A pack deeper than that is scaled down, keeping its densities and its wet or frozen shares. Depth the past hours do not explain is added underneath as settled old snow: scaling a thin pack up instead would turn a film of glaze into 10 cm of ice. With no reported depth the pack is bare ground, and confidence is multiplied by `NO_DEPTH_CONFIDENCE` (0.7).

   **A pass the user reports** (`Preferences::shoveled_at`) goes at the start of the hour it falls in, like `now`. The spin-up then starts at that hour if it is earlier than midnight yesterday, and the pass empties the pack the way a planned pass does: through `plan::replay`, so there is no second way of shovelling. The simulation carries on from bare ground, so what lies now is what fell, melted and froze since. The reported depth still counts the snow that was shovelled away, so the pack is not matched to it, `current_snow_cm` is the simulated depth, and the no-depth confidence factor does not apply. A pass before the forecast's first hour clears at that hour. The verdict echoes the time. `current_snow_cm` is then everything on the ground, all of it from after the pass; it is usually more than Open-Meteo's snowfall over those hours, because the model lays fresh snow down lighter than Open-Meteo's 7:1 ratio before it settles.
2. **Simulate** (`snowpack.rs`). The pack steps forward hour by hour.
3. **Price** (`engine/effort.rs`). The effort to clear the pack at any hour, and the cost of leaving it on the ground.
4. **Plan** (`engine/plan.rs`). Dynamic programming finds the plan of up to four passes with the lowest cost. It runs over 13 perturbed versions of the forecast and minimises the mean cost.
5. **Explain** (`engine/reason.rs`). The label comes from the winning plan. The sentence compares it with the rejected plan that explains it best.

## Snowpack simulation

`api/src/snowpack.rs`, with one layer in `snowpack/layer.rs` and melting, refreezing, drainage and settling in `snowpack/processes.rs`. The pack is a stack of up to 8 layers, from the pavement up. Each layer has:

- frozen mass (snow grains and ice), kg/m²,
- the part of that frozen mass that is refrozen water, kg/m²,
- liquid water held in its pores, kg/m²,
- a thickness, m.

SWE (snow water equivalent, the weight on the ground) is frozen plus liquid mass, in kg/m². 1 kg/m² is 1 mm of water, or 50 kg on a 50 m² driveway. The **frozen mass** alone (snow and ice, without the water in them) decides whether there is anything to shovel. Settling never changes it, and only melting lowers it. The pack also has one surface albedo.

Each hour, `Pack::step` does the following, in this order.

### 1. Precipitation

- **Snowfall.** Open-Meteo gives snowfall in cm at "7 cm of snow = 10 mm of water", so its water equivalent is `snowfall_cm × 10/7` kg/m². The new snow's density comes from the air temperature *T* (°C), after Hedström & Pomeroy (1998):

  ```
  ρ_new = 67.92 + 51.25 · exp(T / 2.59)      for T ≤ 0 °C   (kg/m³)
  ρ_new = min(119.17 + 20 · T, 200)          for T > 0 °C
  ```

  Cold snow is fluffy (about 70 kg/m³ at −6 °C). Snow falling near 0 °C is about 120 kg/m³, and wet flakes above it up to 200. The new snow joins the top layer when both are dry, the top is not a crust, and their densities are within 30 kg/m³. Otherwise it starts a new layer.
- **Albedo refresh.** `α += (0.85 − α) · min(1, snowfall / 10 kg/m²)`. About 7 cm of new snow makes the surface fresh again.
- **Freezing rain.** Rain at *T* < 0 °C freezes on contact: a glaze layer of pure ice (917 kg/m³, all of it refrozen). It merges into a top layer that is already ice.
- **Rain** at *T* ≥ 0 °C soaks into the top layer (after the energy balance below).

With 8 layers already, the two neighbouring layers that differ least (in density, wetness and refrozen share) are merged first.

### 2. Energy balance

The snow surface is taken to be at 0 °C. The net heat flux into it, in W/m², is:

```
Q = (1 − α) · SW                         sun: shortwave radiation, minus what the snow reflects
  + (h_calm + h_wind · u + h_lw) · T     air: sensible heat (calm, plus wind u in m/s) and longwave
  + rain_mm · c_w · T / 3600             rain heat, only when T ≥ 0 °C
```

- `h_calm` = 5 W/(m²·K): turbulent exchange in calm air (free convection).
- `h_wind` = 2 W/(m²·K) per m/s: the bulk transfer formula `ρ_air · c_p · C_H · u` with `C_H ≈ 0.0015` gives 1.3 kg/m³ × 1005 J/(kg·K) × 0.0015 ≈ 2.
- `h_lw` = 4.6 W/(m²·K): incoming longwave radiation grows by about `4σT³` per °C near 0 °C, if the sky radiates at air temperature (overcast).
- `c_w` = 4180 J/(kg·K): rain water cooling from *T* to 0 °C.

Then:

- `Q > 0`: `Q · 3600 / L_f` kg/m² melts in the hour (`L_f` = 334 kJ/kg), from the top layer down. Melted snow becomes liquid water in its layer, and the layer gets thinner. The melt is split between sun, warmth and rain in proportion to their share of the heat. `reason` uses that split to say what melts the snow.
- `Q < 0`: the same amount of liquid water refreezes, from the top down. Refrozen water stays counted, so wet snow that freezes becomes crust or ice.

At 400 W/m² of sunshine on old snow (α = 0.5) and 0 °C air, an hour melts 2.2 kg/m², about 0.7 cm of settled snow. At +5 °C in a 5 m/s wind with no sun, it melts about 1 kg/m² per hour.

### 3. Meltwater

Each layer holds liquid water up to 10 % of its frozen mass (HBV's `CWH`, Bergström 1995). On top of that, a pool of 3 kg/m² (3 mm) stays, because pavement does not drain like soil: that is slush. The pool fills the pores from the bottom up. A glaze has none and a sliver of snow too few, so the water ponds in the snow above them, as it would on the pavement. No layer holds more than fits in its pores. Water beyond a layer's capacity drains to the layer below, and from the bottom layer it runs off. A layer with no frozen mass left disappears, and its water goes to the layer below.

### 4. Settling and albedo decay

After FSM (Essery 2015, compaction option 0), each layer's frozen density relaxes towards a maximum with a time scale of 200 h:

```
ρ ← ρ_max − (ρ_max − ρ) · exp(−1 h / 200 h)
```

`ρ_max` is 300 kg/m³ for cold, dry snow and 500 kg/m³ when the air is at or above 0 °C or the layer is wet. Fresh powder settles to about half its depth in a few days.

In an hour without snowfall, the albedo decays towards 0.5 (FSM): `α ← 0.5 + (α − 0.5) · exp(−1 h / τ)`, with τ = 100 h while it melts and 1000 h when it is cold.

### Condition and stickiness

Each layer has a condition, checked in this order:

| Condition | When | Meaning |
| --- | --- | --- |
| `ice` | refrozen share ≥ 25 % | Mostly refrozen water. Refrozen slush and glaze get here. |
| `slush` | liquid ≥ 15 % of the mass | Soaked, with water pooling in it. |
| `crust` | refrozen share ≥ 3 % | Wet snow that refroze. |
| `wet` | liquid ≥ 2 % of the mass | Moist to wet: heavy and sticky. |
| `powder` | otherwise | Dry snow. |

The pack's condition is the hardest one that makes up at least 20 % of its mass. So a crust under 30 cm of new powder still shows as `crust`, but a thin crust under a deep pack does not.

Stickiness (0 to 1) follows the liquid share *x* of a layer: it rises from 0 to 1 as *x* goes from 0 to 3 % (snowball weather), stays at 1 up to 10 %, then falls to 0.5 at 25 % as soaked slush slops off the shovel again. The pack's stickiness is the mass-weighted mean.

The wetness thresholds loosely follow the liquid water classes of Fierz et al. (2009). Theirs are by volume, and ours are by mass and rounded.

## What needs shovelling

Snow and ice need shovelling from `CLEAR_FROZEN_KG_M2` = 1 kg/m² of frozen water: about 1 cm of fresh snow (at 100 kg/m³), 0.7 cm of Open-Meteo snowfall, or 1 mm of ice. Less is "too little to shovel". The rule goes by weight, not depth, for two reasons:

- **Settling is not melting.** Fresh powder at −10 °C settles from 1.5 cm to under 1 cm in two days without losing a gram. A depth rule called that "melted". By weight it is still there, so it is still shovelled.
- **Ice counts.** 8 mm of freezing rain is under 1 cm thick but weighs 8 kg/m². A depth rule called that "no snow".

So the only way snow goes from "needs shovelling" to "too little" is melting, and `skip_it_melts` always means melt.

The line sorts the labels, the projection and the sentences. The costs the planner adds up have no line. What leaving snow costs grows with its weight: nothing up to `NEED_FROM_KG_M2` = 0.5 kg/m², in full from 1 kg/m², and in proportion between (`effort::need`). With a line, a plan's cost jumped as the snow crossed it, and a little more snowfall could move the crossing by an hour and make a plan cheaper. See [Monotonicity](#monotonicity).

**Why 1 kg/m² and not 2–3.** A heavier line (2.5 kg/m², the weight of 1 cm of settled snow) breaks one of the product owner's examples. Snow left under the line after the last pass needs no pass of its own. So with snow falling until 15:00, the planner shovelled at 13:00 and left the last 2 cm of fluff (1.7 kg/m²) lying.

## Effort model

`api/src/engine/effort.rs`. Effort is roughly minutes of work for a 50 m² driveway. Only the ratios between plans matter for the choice, but the minutes are shown to people, so they should be plausible: a 10 cm snowfall of cold powder takes 25 to 40 minutes, and 10 cm of settled snow about an hour.

**Hardness** of a layer is the effort per kg relative to pushing powder:

```
hardness = 1
         + 1  · clamp((ρ_bulk − 150) / (400 − 150), 0, 1)    lift: dense snow has to be lifted, not pushed
         + 1  · stickiness                                     it clings to the shovel
         + 10 · √(refrozen share)                              chipping crust and ice
```

That gives 1 for powder, about 2–3 for wet, sticky or slushy snow, 3–7 for crust and 7–12 for ice (12 for glaze, which is all refrozen). The square root makes even a little refreezing expensive, as a crust is.

**A pass** over the pack:

```
work        = 1 · Σ_layers (mass · hardness) · (1 + depth_cm / 30)
pass_effort = 15 + work
```

The 15 minutes are paid once per pass (getting ready, the tools, the edges). Deep snow is thrown, not pushed, so the load costs more than in proportion to depth. `clear_effort`, the effort shown for an hour in the projection, is `pass_effort` when there is something to shovel and 0 when there is too little.

**Leaving** the snow costs a little every hour, `need · 0.5 · min(1, depth_cm / 10)` minutes, for walking through it and tracking it inside. `need` is 0 up to 0.5 kg/m², 1 from 1 kg/m², and linear between, so snow that is too little to shovel costs nothing. The nuisance is what makes "shovel once it stops" beat "shovel tomorrow" when the effort is the same.

**What is left when the window ends** (`left_over`) is priced with the tail, the forecast's remaining hours, run without their snowfall. Snow that falls after the window is the next plan's concern. The snow costs its nuisance through the whole tail; once the tail melts it below 0.5 kg/m², that is nothing. Then, with `stays` = `need` at the end of the forecast:

```
left_over = nuisance through the tail
          + stays       · (pass_effort at the end of the window + 24 h of its nuisance)
          + (1 − stays) · work of what is left, its water drained
```

- Snow that is still there when the forecast ends (`stays` = 1) is cleared then, as it was at the end of the window, after lying 24 more hours (`TAIL_HOURS`). So leaving snow that stays costs more than a pass at the end of the window.
- Snow the tail melts (`stays` = 0) costs its nuisance until then and the `work` of the remainder without the overhead. The remainder will be cleared with the next snow, so it costs its share of a pass, not a pass of its own. If it cost nothing, the planner would shovel early to leave a free remainder. Its water drains away before then, so only the snow and ice count.
- In between, the two blend. The pass is dearer than any remainder under 1 kg/m² (at most 12 minutes for 1 kg/m² of ice, against 15 minutes of overhead alone), so more snow never makes the blend cheaper.

A pass costs its overhead even on bare ground. Plans that pass on nothing in every version of the forecast are never the cheapest, so they need no rule against them.

With `Preferences::clear_by`, every daily deadline costs `need · 120` minutes (`DEADLINE_PENALTY_MIN`), for the snow still there. A pass at the deadline hour is in time.

## Planner

`api/src/engine/plan.rs` and `plan/segments.rs`.

A plan is up to `MAX_PASSES` = 4 shovel passes at states of the window, or none. A pass clears the pack to bare ground, and the simulation goes on from there. The cost of a plan is

```
cost = Σ (nuisance of the snow lying, every hour)
     + Σ (pass_effort at each pass)
     + left_over, for what is left when the window ends
     + deadline penalties
```

Because a pass resets the pack, the cost splits into segments that do not depend on each other: from the pack now to the first pass, from bare ground at one pass to the next, and from the last pass to the end. `Tables::simulate` runs every segment once: one run from the pack now, and one run from bare ground starting at each state, each followed by the tail. With about 49 states that is about 1,200 simulated hours per forecast, plus up to a day of tail for each run that ends with snow. Scoring a plan is then a few additions.

**Dynamic programming.** `on[k][s]` is the cheapest way on from bare ground at state `s` with at most `k` more passes:

```
on[0][s] = stay[s]
on[k][s] = min(stay[s], min over e > s of pass[s → e] + on[k − 1][e])
best     = min(stay_from_now, min over a of pass[now → a] + on[MAX_PASSES − 1][a])
```

Ties go to fewer, earlier passes. The search covers every plan of up to 4 passes on the hourly grid, in O(MAX_PASSES · n²).

**Which plans compete.** Every plan on the grid, whatever the forecast: no hour is ruled out for having too little snow. Only one rule looks at the forecast:

- **Leaving it all needs a melt.** The empty plan competes only when the forecast as is has no snow to clear in the window, or gets it below the line by the end of the forecast (`LeftAlone::may_leave` in `engine/left_alone.rs`, the same rule that sets `melt_by`). So `skip_it_melts` always has a `melt_by`, even when the melt comes after the window. Without the rule, leaving 8 mm of freezing rain on bare ground won, because three of the 13 versions turn it into plain rain, and thin ice costs almost no nuisance while it waits. More snow can only take the empty plan out, never put it in, so the rule cannot make the best plan cheaper. The monotonicity test checks that.

Every other plan competes always, so that more snow cannot open a cheaper plan. Earlier versions only planned a pass where the forecast as is had 0.5 kg/m² or more. 10% more snowfall could then open an hour and a cheaper plan with it.

So a pass can go where the forecast as is has almost nothing, when the colder versions have snow there: around 0 to 2 °C, where a degree or two turns rain into snow. On 2,000 random forecasts, 88 plans had such a pass. The pass is then described over the ensemble, like its effort (see [Verdict](#verdict)).

Alternatives are for explaining, not choosing, so they keep that rule: every pass of an alternative goes where the forecast as is has 0.5 kg/m² (`NEED_FROM_KG_M2`) or more. Otherwise "shovelling sooner" could mean shovelling bare ground.

**Why up to 4 passes.** The issue asked for 0 to 3. Each pass carries 15 minutes of overhead, so extra passes only win when a lot of snow falls: the `heavy_snowfall` fixture (45 cm of snowfall in 30 hours) gets three, and four-pass plans come close. With a cap of 3, a storm like that would sit at the cap, and the planner could not say whether another pass would help. A fourth pass costs the search one more row of the table, so it is cheap to allow. Snow that is still on the ground at the end is counted in the effort, and `reason` says so.

### Ensemble and confidence

`api/src/engine/ensemble.rs`. The search runs on 13 versions of the forecast: the forecast as is, plus every combination of temperature −1.5, −0.5, +0.5 and +1.5 °C with snowfall ×0.7, ×1.0 and ×1.3. Shifting the temperature also moves precipitation between rain and snow: the snow share of precipitation falls linearly from all snow at 0 °C to all rain at 2 °C, and the shift moves an hour's share by as much as it moves that line. Then snowfall is scaled. The tail is perturbed the same way.

The tables are averaged over the 13 versions, and the plan is chosen on the averages: the plan with the lowest *expected* cost, so a plan that is cheap in most futures beats one that is cheapest in one. Each version's own best plan is found too. Two plans are **similar** when they have the same number of passes, each within 3 hours (`SIMILAR_HOURS`).

```
confidence = agreement × coverage × observed
agreement  = share of the 13 versions whose own best plan is similar to the chosen one
coverage   = 0.5 + 0.5 × min(1, hours in the window / 48)
observed   = 1, or 0.7 when the forecast reports no snow depth
```

The web app shows 80 % or more as high, 60 % or more as medium, and anything lower as low confidence.

### Alternatives

`alternatives` lists up to two rejected plans. Plans similar to the chosen one are skipped. The candidates are:

- **Wait**: the cheapest plan whose first pass comes once a pass costs 1.25 times (`DEGRADE_RATIO`) the chosen first pass, and more than 3 hours later.
- **Sooner**: the cheapest plan whose first pass is more than 3 hours earlier.
- **Fewer**: the cheapest plan with one pass less, when the chosen plan has two or more.
- **Leave**: no passes.
- **Shovel**: when the chosen plan is to leave the snow, the cheapest plan that shovels.

The first alternative is the one `reason` compares against: of Wait, Sooner and Fewer, the one that costs the most effort (the strongest argument), else Leave or Shovel. The second is the cheapest remaining plan not similar to the first. An alternative's `expected_effort` is the mean effort of its passes plus clearing what is left at the end. It leaves out the nuisance of snow lying, so a rejected plan can show about the same effort as the chosen one.

## Verdict

The label comes from the chosen plan:

| `verdict` | When |
| --- | --- |
| `no_snow` | No passes, and too little to shovel now and in the whole window. |
| `skip_it_melts` | No passes, and enough to shovel now or in the window. It melts before the forecast ends. |
| `shovel_now` | The first pass is within 2 hours (`SHOVEL_NOW_HOURS`). |
| `shovel_later` | One pass, later. |
| `shovel_twice` | Two or more passes, the first one later. |

`melt_by` is set for `skip_it_melts` only. It is the time after the last state with something to shovel, so a melt that is followed by fresh snow does not count. When the snow is still there at the end of the window, it is the hour the tail melts it, which can be up to a day after the window.

A pass is described the way it was priced, over the 13 versions: `plan[].expected_effort` and `plan[].depth_cm` are their means for the pack just before the pass. `plan[].condition` is the forecast as is, unless that has under 0.5 kg/m² to clear at the pass; then it is the condition most versions with something to clear have, the harder one on a tie. `depth_cm` is at least 0.1 cm (`MIN_PASS_DEPTH_CM`), and the sentences in `reason` give depths under 1 cm with a decimal, so no pass is ever "0 cm". The chart, `hourly_projection`, is the forecast as is. It can show less snow at a pass than the pass's `depth_cm`, or none: the pass is there for the colder versions. `plan[].snow_stops` is true when it snowed in the hour before the pass and the next 6 hours are dry (`SNOW_STOP_HOURS`): the web app then says "Shovel after 15:00", and otherwise "Shovel at 22:00".

## Reason

`api/src/engine/reason.rs` builds one to three sentences from facts the simulation computed. Nothing in it knows the scenario names.

- **When.** "now", "at 15:00", "tomorrow at 07:00". A pass with `snow_stops` is "after 15:00, when the snow stops".
- **Why**, from the first alternative:
  - Wait: "Waiting until tomorrow 03:00 means 1.5× the effort, because it freezes into a crust by then." The "because" names the condition the snow turns into, or "more snow falls on top" when it is deeper.
  - Sooner, naming every pass of the alternative: "Shovelling tomorrow at 05:00 and again after 15:00 means 25% more effort, as snow keeps falling until tomorrow 15:00."
  - Fewer: "Shovelling only twice takes about as long, but lets up to 37 cm pile up in between."
  - Leave: "It stays below freezing (high -6 °C): left alone, 10 cm is still there in 48 h." When the tail melts it, "It would melt by Sat 21:00, but lying there until then costs more than clearing it."
  - "before it freezes" or "while it is still powder" is added to a first pass when waiting turns the snow into crust or out of powder.
- **Effort wording.** Two or more times the effort: "3× the effort". From 1.45: "1.5× the effort". From 1.1: "40% more effort". Below that, the alternative "saves nothing" or "takes about as long".
- **Skip.** "6 cm of snow on the way in the next 24 h. Temperatures up to +6 °C should melt it by tomorrow 13:00, so leave it. That saves up to about 35 min of shovelling." Each heat source behind at least 10 % of the melt is named.
- **No snow.** "No snow on the ground, and what falls in the next 48 h is too little to shovel."
- Snow still on the ground when the window ends adds "Even so, about 12 cm is still on the ground in 48 h."

## Output

`Verdict` is the engine's answer. `/v1/verdict` serves it without `hourly_projection` (and adds `latitude`, `longitude` and `generated_at`), and `/v1/forecast` serves the projection. This is the API's documented example (`api/openapi.json`), which a test checks against the engine's answer for the `wet_then_freeze` fixture:

```json
{
  "verdict": "shovel_later",
  "plan": [
    { "at": "2026-12-10T23:00:00+01:00", "expected_effort": 27.73, "depth_cm": 4.85, "condition": "wet", "snow_stops": false }
  ],
  "snow_condition_now": null,
  "alternatives": [
    {
      "plan": [{ "at": "2026-12-11T03:00:00+01:00", "expected_effort": 42.49, "depth_cm": 4.72, "condition": "crust", "snow_stops": false }],
      "expected_effort": 42.49
    },
    {
      "plan": [
        { "at": "2026-12-10T19:00:00+01:00", "expected_effort": 17.89, "depth_cm": 1.27, "condition": "wet", "snow_stops": false },
        { "at": "2026-12-10T23:00:00+01:00", "expected_effort": 24.15, "depth_cm": 3.64, "condition": "wet", "snow_stops": false }
      ],
      "expected_effort": 42.05
    }
  ],
  "melt_by": null,
  "confidence": 0.92,
  "current_snow_cm": 0.0,
  "new_snow_next_24h_cm": 6.0,
  "reason": "Shovel at 23:00, before it freezes. Waiting until tomorrow 03:00 means 1.5× the effort, because it freezes into a crust by then."
}
```

Each `hourly_projection` entry is the pack if nobody shovels, at the end of that hour:

```json
{ "time": "2026-12-10T19:00:00+01:00", "temperature_c": 0.5, "snowfall_cm": 1.5, "rain_mm": 0.0, "melt_cm": 0.06,
  "snow_depth_cm": 1.57, "swe_kg_m2": 2.14, "condition": "wet", "shovel_effort": 19.51 }
```

All times carry the location's UTC offset.

## Tests

- `api/src/engine/scenarios.rs` has fixture forecasts shaped like Open-Meteo answers: the product owner's six examples (`wet_then_freeze`, `powder_then_mild`, `melts`, `slush_then_snow`, `snow_until_afternoon`, `heavy_snowfall`), plus `steady_freeze` and `no_snow`. `api/src/engine/tests.rs` checks that each gets the intuitive plan, and covers edge cases: a dusting, a melt followed by new snow, freezing rain on snow and on bare ground, settling at −10 °C, snow that melts just after the window, snow that goes on past the window, a `clear_by` deadline. `api/src/engine/tests/inputs.rs` covers the starting pack (a thaw yesterday, depth the past hours do not explain, missing depth) and forecasts with no hours ahead. `api/src/engine/tests/shoveled.rs` covers a pass the user reports: shovelled now with no snow ahead is `no_snow`; shovelled 6 h ago with 5 cm since and a freeze ahead plans for the 5 cm only; before a long snowfall, only the starting depth changes; melt and refreeze go on after it.
- `api/src/engine/tests/sanity.rs`: the monotonicity checks below (each plan's cost, the best plan's cost, the search against plans priced on their own), no pass on "0 cm", a colder forecast (in 0.5 °C steps) never turning "it stays" into "it melts", and the CPU budget.
- `api/src/snowpack/tests.rs` checks the simulation on its own: density, settling, melt, refreeze, drainage, glaze.

### Monotonicity

More snow should never make the plan cheaper. That holds by construction, up to the snowpack:

1. **A fixed set of plans.** Which plans compete does not depend on the snowfall (see [Planner](#planner)). The one rule that looks at the forecast, "leaving it all needs a melt", can only take the empty plan out as snow grows.
2. **No jumps in a plan's cost.** Nuisance, deadlines and what is left at the end grow with the snow's weight, without a line (see [What needs shovelling](#what-needs-shovelling)). A pass costs its overhead plus its work, whatever is there.
3. So each plan's cost rises with the snowfall as long as more snowfall means more snow on the ground, and the cheapest of a fixed set rises with them.

The third step is up to the simulation, and it holds only nearly. Two cases turned up:

- **The pool** (fixed). The pool on the pavement used to sit in the bottom layer only. When more snow left a sliver of snow or glaze at the bottom, it had no room for the pool, and the water ran off instead of turning into slush and then ice. One plan's cost dropped by 31 % (4.3 minutes) from ×1.05 to ×1.1. The pool now fills the pores from the bottom up (see [Meltwater](#3-meltwater)), and that is gone.
- **Layer merging** (a known limit). The pack keeps at most 8 layers. A ninth merges the two most alike, and which two that is can change with a little more snow. Merging two wet layers makes one that refreezes to near-ice; merging two dry ones does not. Hardness grows with the square root of the refrozen share, so the effort differs. The worst case seen: seed 61,078, ×1.05 to ×1.1, doing nothing costs 8.66 then 8.35 minutes, 2.07 % of a pass's overhead. Allowing 16 layers did not help: it removed that drop but made another, in the tests' own seeds.

`api/src/engine/tests/sanity.rs` checks this on random forecasts (`scenarios::random_forecast`: spells of 6 to 18 hours, dry, snowy or rainy, from −8 to +6 °C, over a random depth). It multiplies the snowfall of the hours after now by 1, 1.05, 1.1, 1.25, 1.5, 2 and 3 in turn, leaving the past as it is. What is checked is the cost, the number the planner minimises: effort plus the nuisance of snow lying around. A drop is measured against the cost, or against one pass's overhead (15 minutes) when the cost is smaller, so that a 10-second wobble on a 10-second cost does not count, and may be at most 2 %. No seed is left out.

- `every_plan_costs_more_with_more_future_snowfall`: 200 forecasts (seeds 22,000 to 22,199), and for each, doing nothing, every one-pass plan and 200 random plans of two to four passes, priced on their own. Worst drop: 0.45 % (0.31 minutes).
- `more_future_snowfall_never_lowers_the_cost_of_a_random_forecast`: the best plan for 2,000 forecasts (seeds 20,000 to 21,999; earlier versions were tuned looking at 0–299 and 1,000–1,599). The best plan's cost never dropped. The rule for leaving the snow never let the empty plan back in. The same plan's effort never dropped.
- `the_search_finds_the_cheapest_plan`: the search's answer costs what the plan costs on its own, and no sampled plan is cheaper.

**Effort is not the objective.** With more snow, a plan that shovels less and lets the snow lie longer can win. Its cost is higher, its effort lower. On the 2,000 forecasts the largest such drop is 17 % (seed 20,766, ×1.05 to ×1.1: shovel now becomes shovel at the end of the window, cost +0.5 %, effort −17 %). So the test holds the effort to the tolerance only when the plan stays the same.

On seeds the tests never ran:

| Seeds | What | Worst drop |
| --- | --- | --- |
| 80,000–81,999 | best plan | none; effort of the same plan: none |
| 40,000–41,999 | best plan | none |
| 60,000–61,999 | best plan | 2.07 % (seed 61,078, layer merging, 0.31 minutes) |
| 52,000–52,199 | every plan | 0.33 % (0.65 minutes) |
| 30,000–30,199 | every plan | 0.64 % (0.41 minutes) |
| 32,000–32,199 | every plan | none (31 % before the pool fix) |

The tests run in 2 s on 14 cores. `cargo test` builds with `opt-level = 1` (`[profile.test]` in `api/Cargo.toml`), which makes them about 7 times faster than unoptimised, and the sweeps spread their seeds over the cores.

**CPU budget.** Workers allow 50 ms of CPU per request. `a_verdict_fits_the_cpu_budget` times a verdict for every fixture and fails above 50 ms in a test build or 10 ms in a release build. A release native build takes 0.17 to 0.61 ms per verdict (the slowest is `heavy_snowfall`).

On the Workers runtime, the WASM build under `wrangler dev` (workerd, release build) answers a cached `/v1/verdict` in a median 2.5 to 2.9 ms (mean 2.8 to 3.2 ms, p90 under 4.2 ms), against 2.3 to 2.5 ms for `/health` (mean 2.5 to 2.8 ms). The engine runs on every request, since the cache holds the forecast, not the verdict. So reading the cache, parsing the forecast, planning and writing the answer take well under 1 ms. That was measured over 600 requests each, for two busy forecasts and one dry one: 10 cm on the ground, then six-hour spells of snow, rain and frost (a four-pass plan), and 30 hours of heavy snow (three passes). That is one machine, not a benchmark, but it is far from 50 ms.

## Constants

| Constant | Value | Source or reason |
| --- | --- | --- |
| `CLEAR_FROZEN_KG_M2` | 1 kg/m² of frozen water | About 1 cm of fresh snow or 1 mm of ice: below it, a path is walkable without shovelling. See [What needs shovelling](#what-needs-shovelling). |
| `NEED_FROM_KG_M2` | 0.5 kg/m² | Leaving snow starts to cost from half of the line, in full from the line. Alternatives only shovel this much or more. |
| `MIN_PASS_DEPTH_CM` | 0.1 cm | A pass never shows less: a glaze of ice thinner than that shows 0.1 cm. |
| `HORIZON_HOURS` | 48 h | Passes are planned this far ahead. Beyond that the forecast is too uncertain to plan on. |
| `SHOVEL_NOW_HOURS` | 2 h | A first pass this soon is "shovel now". |
| `SWE_PER_SNOWFALL_CM` | 10/7 kg/m² per cm | Open-Meteo's own conversion: 7 cm of snowfall is 10 mm of water. |
| New-snow density | 67.92 + 51.25·e^(T/2.59), max 200 above 0 °C | Hedström & Pomeroy (1998). The warm branch is ours. |
| `OLD_SNOW_DENSITY_KG_M3` | 250 kg/m³ | Snow already on the ground before the forecast: a few days old. |
| `ICE_DENSITY_KG_M3` | 917 kg/m³ | Physical constant. |
| `LATENT_HEAT_FUSION_J_KG` | 334,000 J/kg | Physical constant. |
| `WATER_HEAT_J_KG_K` | 4,180 J/(kg·K) | Physical constant. |
| `SENSIBLE_CALM_W_M2_K` | 5 W/(m²·K) | Free convection in calm air. An estimate, so that still, mild air still melts. |
| `SENSIBLE_PER_WIND_W_M2_K` | 2 W/(m²·K) per m/s | Bulk transfer, `ρ c_p C_H` with `C_H ≈ 0.0015`. |
| `LONGWAVE_W_M2_K` | 4.6 W/(m²·K) | `4σT³` at 273 K. |
| `DEFAULT_WIND_MS` | 3 m/s | When the forecast has no wind. |
| `ALBEDO_FRESH`, `ALBEDO_MIN` | 0.85, 0.5 | After FSM (Essery 2015). |
| `ALBEDO_REFRESH_KG_M2` | 10 kg/m² | FSM. |
| `ALBEDO_DECAY_COLD_H`, `ALBEDO_DECAY_MELT_H` | 1000 h, 100 h | FSM. |
| `MAX_DENSITY_COLD_KG_M3`, `MAX_DENSITY_WET_KG_M3` | 300, 500 kg/m³ | FSM, compaction option 0. |
| `SETTLING_H` | 200 h | FSM. |
| `HOLDING_CAPACITY` | 0.1 | HBV's `CWH` (Bergström 1995). |
| `POND_KG_M2` | 3 kg/m² | Our estimate of water that pools on pavement, from the bottom layer up. |
| `CRUST_REFROZEN`, `ICE_REFROZEN` | 3 %, 25 % | Our estimates. |
| `WET_LIQUID`, `SLUSH_LIQUID` | 2 %, 15 % by mass | Loosely after Fierz et al. (2009). |
| `CONDITION_MIN_SHARE` | 20 % | Our estimate. |
| `MERGE_DENSITY_KG_M3`, `MAX_LAYERS` | 30 kg/m³, 8 | Bookkeeping: enough layers for a few days of weather. |
| `PASS_OVERHEAD_MIN` | 15 min | Our estimate. |
| `MIN_PER_KG_M2` | 1 min per kg/m² | Pushing 50 kg of powder on 50 m². Tuned so that a 10 cm powder snowfall takes 25 to 40 minutes. |
| `PUSH_DENSITY_KG_M3`, `LIFT_DENSITY_KG_M3` | 150, 400 kg/m³ | Our estimates. |
| `LIFT_EXTRA`, `STICKY_EXTRA`, `ICE_EXTRA` | 1, 1, 10 | Our estimates. Ice is "far more costly than powder". |
| `THROW_DEPTH_CM` | 30 cm | Our estimate. |
| `NUISANCE_MIN_PER_H`, `NUISANCE_FULL_CM` | 0.5 min/h, 10 cm | Our estimates. Small, so that it breaks ties and never outweighs a pass. |
| `TAIL_HOURS` | 24 h | Snow the forecast does not melt is cleared when it ends, after lying this much longer. Our estimate. |
| `DEADLINE_PENALTY_MIN` | 120 min | Our estimate. Not used by the API yet. |
| `MAX_PASSES` | 4 | See [Why up to 4 passes](#planner). |
| `SIMILAR_HOURS` | 3 h | Plans this close count as the same plan, for confidence and alternatives. |
| `DEGRADE_RATIO` | 1.25 | "Waiting" means waiting until a pass costs a quarter more. |
| `SNOW_STOP_HOURS` | 6 h | "When the snow stops" needs this many dry hours after. |
| Ensemble | ±0.5, ±1.5 °C; ×0.7, ×1.3 snowfall | The issue's suggested ranges. The rain/snow band is 0–2 °C. |
| `NO_DEPTH_CONFIDENCE` | 0.7 | A missing snow depth makes the starting pack a guess. |

## Known limits

- **Not calibrated.** No constant has been fitted to observations, and the effort model is our own estimate. Treat the minutes as rough and the comparisons between plans as the point. Tune with real outcomes.
- **No cold content.** The snow surface is always taken to be at 0 °C, and a layer has no temperature. Snow that has been at −15 °C for a week melts as soon as the air is mild, where real snow would first have to warm up. A cold snap also does not store cold, so wet snow refreezes only while the net heat flux is negative.
- **No heat conduction.** Melt and refreezing work from the top down, and buried layers neither insulate nor are insulated. Wet snow under fresh powder refreezes as fast as wet snow at the surface would.
- **No ground heat.** Pavement that is warmer than the snow, or sun-warmed asphalt, melts snow from below in reality. That is not modelled.
- **Clear nights.** Longwave radiation assumes an overcast sky at air temperature. Under a clear sky the snow loses more heat, so a clear night just above 0 °C may refreeze in reality while the model melts.
- **Dew point is fetched but not used.** Condensation on mild, humid days speeds melting, and sublimation in dry wind slows it. Neither is modelled.
- **Snowfall depth.** The engine uses Open-Meteo's snowfall as water and applies its own density. Cold powder (about 70 kg/m³) is therefore about twice as deep as Open-Meteo's snowfall in cm, and wet snow shallower.
- **A synthetic ensemble.** The 13 versions shift the whole forecast by the same amount. Real forecast errors grow with lead time and vary in timing. Open-Meteo's ensemble API would be better, at the cost of a second upstream request.
- **Shovelling clears everything.** A pass leaves bare ground. No residue, no salt or sand, no snow piled at the edges.
- **The horizon.** Passes are planned only on the hourly grid of the next 48 hours. Snow left at the end of the window is priced, not planned. The tail after the window runs without its snowfall, so snow that falls after the window and buries the old snow does not delay its melt in the model.
- **A soft line.** Between 0.5 and 1 kg/m², leaving snow costs part of what leaving it costs above the line. The labels and the projection still use the line, so a plan can shovel snow the projection calls "too little to shovel", or leave snow it does not.
- **Passes on snow the forecast barely has.** The plan follows the ensemble, so it can shovel at an hour when the forecast as is has almost no snow, and the chart shows less than the pass. See [Verdict](#verdict).
- **Layer merging.** The pack keeps 8 layers and merges the two most alike when a ninth comes. Which two can change with a little more snow, and so can the effort: on random forecasts, up to 2 % of a pass's overhead less for more snow. See [Monotonicity](#monotonicity).

## Sources

- Hedström, N. R. & Pomeroy, J. W. (1998). Measurements and modelling of snow interception in the boreal forest. *Hydrological Processes* 12, 1611–1625. New-snow density.
- Essery, R. (2015). A factorial snowpack model (FSM 1.0). *Geoscientific Model Development* 8, 3867–3876. Albedo and compaction.
- Bergström, S. (1995). The HBV model. In Singh, V. P. (ed.), *Computer Models of Watershed Hydrology*, 443–476. Water holding capacity (`CWH` = 0.1).
- Fierz, C. et al. (2009). *The International Classification for Seasonal Snow on the Ground.* UNESCO-IHP. Liquid water content classes.
- Open-Meteo, [Weather Forecast API](https://open-meteo.com/en/docs): hourly variables, and the snowfall conversion (7 cm of snow = 10 mm of water).

# Home Assistant

Two ways in: the **Shovel or Melt integration**, installed with [HACS](https://hacs.xyz) and set up in the UI with no YAML, or the [RESTful integration](https://www.home-assistant.io/integrations/rest/) with a few lines of YAML ([below](#with-yaml-the-restful-integration)). Both poll the free [public API](../api/openapi.json), which needs no key.

## Install with HACS

[![Open your Home Assistant instance and open a repository inside the Home Assistant Community Store.](https://my.home-assistant.io/badges/hacs_repository.svg)](https://my.home-assistant.io/redirect/hacs_repository/?owner=LLjo&repository=shovelormelt&category=integration)

The badge opens HACS on your Home Assistant with the repository filled in. By hand:

1. In HACS, open the menu (⋮) → **Custom repositories**, add `https://github.com/LLjo/shovelormelt` with the type **Integration**.
2. Search HACS for **Shovel or Melt**, open it and **Download**.
3. Restart Home Assistant.
4. **Settings → Devices & services → Add integration**, search for **Shovel or Melt**.

The form starts at your home location (Settings → System → General) and a 50 m² driveway. Change the name, the coordinates or the area (5 to 2000 m²) if you like; the coordinates are rounded to 2 decimals (about 1 km). It asks the API once before it saves, so a location or an area the API refuses shows as an error on the form. Add the integration again for another location; the same location to 2 decimals is refused as already set up. To change the location or the area later: the integration's **Configure** button.

Without HACS, copy `custom_components/shovelormelt` from this repository into the `custom_components` folder of your Home Assistant configuration (next to `configuration.yaml`) and restart, then add it as in step 4.

## Entities

Each location is one device, "Shovel or Melt" and its name ("Shovel or Melt Home" for a location called Home), with these entities. The entity IDs below are for Home; they follow the device name.

| Entity | State |
| --- | --- |
| `sensor.shovel_or_melt_home_verdict` | The verdict: `no_snow`, `no_need`, `skip_it_melts`, `shovel_now`, `shovel_later` or `shovel_twice` ([meanings](#sensor)), shown as "Nothing to shovel", "Shovel later" and so on. Attributes: `reason` (one to three sentences, ready for a notification), `plan` (the passes, as [below](#sensor)), `melt_by` and `confidence` (0 to 1). |
| `sensor.shovel_or_melt_home_next_shovel_time` | The first pass of the plan, a timestamp: dashboards show it as "in 3 hours". `unknown` when there is nothing to shovel. |
| `sensor.shovel_or_melt_home_snow_on_the_ground` | Snow on the ground now, in cm. |
| `sensor.shovel_or_melt_home_new_snow_next_24h` | Snowfall forecast for the next 24 hours, in cm. |
| `sensor.shovel_or_melt_home_confidence` | The verdict's confidence, in %. |
| `binary_sensor.shovel_or_melt_home_shovel_needed` | `on` when the plan has a pass within 12 hours (the current hour counts), handy as an automation condition. |
| `button.shovel_or_melt_home_mark_as_shoveled` | Press it when you have cleared the driveway ([below](#tell-it-you-shoveled)). |
| `datetime.shovel_or_melt_home_last_shoveled` | When you last cleared the driveway; `unknown` if you have not, or it was more than 72 hours ago. Set it to an earlier time if you shoveled a while ago. |

The integration polls every 30 minutes, as often as the API refreshes its forecast. When the API cannot answer, the entities become `unavailable` until the next poll that succeeds. When it answers 429 (more than 20 requests a minute from your IP) or 503 with `Retry-After`, the integration sends nothing before that time, also when you refresh by hand.

## Tell it you shoveled

The API assumes nobody has touched the snow. Once you have cleared the driveway, tell it, and the verdict and the snow sensors count only the snow that falls (and melts or freezes) after that, like "It's shoveled" and "Earlier…" in the web app. There are three ways:

- **Press the button** "Mark as shoveled". "Last shoveled" becomes now and the integration asks the API at once, without waiting for the next poll.
- **Set "Last shoveled"** to the time you did it, if that was earlier (Settings → Devices & services → Shovel or Melt → the device, or the `datetime.set_value` action). A time in the future becomes now. The API takes times up to 72 hours back: an older one is not kept, and the entity is `unknown` once the time is older than that.
- **Call the action** `shovelormelt.mark_shoveled`, from a script or an automation. Its target is the "Last shoveled" entity (or a device or area that has it), and its optional `time` defaults to now. A time without a UTC offset is read in your Home Assistant time zone.

  ```yaml
  actions:
    - action: shovelormelt.mark_shoveled
      target:
        entity_id: datetime.shovel_or_melt_home_last_shoveled
      data:
        time: "2026-12-10 08:00:00" # leave out for now
  ```

The time is kept per location and survives a restart of Home Assistant. The first poll after the restart sends it again, as long as it is still within 72 hours. Removing the location forgets it. The button and "Last shoveled" work while the API is down too: the time is saved, and the next poll that succeeds uses it.

### A card with the button

A dashboard card with the verdict, when to shovel, and the button (Edit dashboard → Add card → Manual; replace `home` with your location's name):

```yaml
type: entities
title: Driveway
entities:
  - entity: sensor.shovel_or_melt_home_verdict
  - entity: sensor.shovel_or_melt_home_next_shovel_time
  - entity: sensor.shovel_or_melt_home_snow_on_the_ground
  - entity: datetime.shovel_or_melt_home_last_shoveled
  - entity: button.shovel_or_melt_home_mark_as_shoveled
    name: It's shoveled
    action_name: Shoveled
```

## Automation: tell me when it is time to shovel

This automation sends a notification when the first pass of the plan is due: when its time comes, or right away when a poll brings a plan whose first pass is already here. It sends nothing when the plan is to leave the snow. Replace `notify.mobile_app_my_phone` with your own notifier (Settings → Developer tools → Actions, search for `notify.`), and `home` in the entity IDs with your location's name. In the automation editor, ⋮ → **Edit in YAML** and paste it without the first line.

```yaml
automation:
  - alias: "Snow: tell me when to shovel"
    triggers:
      # The next shovel time has come (or was already here when the plan arrived).
      - trigger: template
        value_template: >-
          {% set at = states('sensor.shovel_or_melt_home_next_shovel_time') %}
          {{ at not in ['unknown', 'unavailable'] and as_datetime(at) <= now() }}
    conditions:
      # At most one notification every 3 hours.
      - condition: template
        value_template: >-
          {{ this.attributes.last_triggered is none
             or now() - this.attributes.last_triggered > timedelta(hours=3) }}
    actions:
      - action: notify.mobile_app_my_phone
        data:
          title: "Time to shovel"
          message: "{{ state_attr('sensor.shovel_or_melt_home_verdict', 'reason') }}"
```

How it behaves (a plan that moves, the current hour, repeats) is explained with the [same automation for the RESTful sensor](#automation-tell-me-when-it-is-time-to-shovel-1).

## Next steps for the integration

- Submit it to the HACS default store, so users find it in HACS without adding a custom repository.
- Add its icon and logo to [home-assistant/brands](https://github.com/home-assistant/brands), so the integration shows them instead of a placeholder (the HACS check `brands` is skipped in CI until then).

## With YAML: the RESTful integration

The RESTful integration polls the API with a few lines of YAML and needs nothing installed.

### Sensor

Add this to `configuration.yaml` and replace the coordinates with yours. The API rounds them to 2 decimals (about 1 km) anyway. It refreshes its forecast every 30 minutes, so polling more often than `scan_interval: 1800` gains nothing.

```yaml
rest:
  - resource: "https://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07"
    scan_interval: 1800
    sensor:
      - name: "Shovel or melt"
        unique_id: shovelormelt_verdict
        icon: mdi:snowflake-melt
        # no_snow, no_need, skip_it_melts, shovel_now, shovel_later or shovel_twice
        value_template: "{{ value_json.verdict }}"
        json_attributes:
          - plan
          - snow_condition_now
          - melt_by
          - confidence
          - reason
          - current_snow_cm
          - new_snow_next_24h_cm
```

This creates `sensor.shovel_or_melt`. Its state is the verdict:

| State | Meaning |
| --- | --- |
| `no_snow` | A trace at most for the next 48 hours: about 1 cm of fresh snow, or a third of a millimetre of ice. |
| `no_need` | There is snow, but it is not worth shovelling: under about 3 cm of light powder (a broom will do) or 1 mm of ice, or snow that stays and costs about as much to clear as to leave. |
| `skip_it_melts` | There is snow to clear, but it melts before shovelling pays off. `melt_by` says when. |
| `shovel_now` | The first pass is now or within 2 hours. |
| `shovel_later` | One pass, later. `plan` says when. |
| `shovel_twice` | Two or more passes, the first one later. |

The attributes are:

| Attribute | Example | Meaning |
| --- | --- | --- |
| `plan` | `[{"at": "2026-12-11T15:00:00+01:00", "expected_effort": 41.11, "depth_cm": 17.31, "condition": "powder", "snow_stops": true}]` | When to shovel, in order. Empty when there is no need. `expected_effort` is roughly minutes for your driveway (50 m² unless you pass `area_m2`). `snow_stops`: the snow stops at that time. |
| `snow_condition_now` | `slush` | `powder`, `wet`, `slush`, `crust` or `ice`. `null` with no snow on the ground. |
| `melt_by` | `2026-12-11T13:00:00+01:00` | For `skip_it_melts`: from this hour on, too little is left to clear. It can be more than 48 hours ahead. `null` otherwise. |
| `confidence` | `0.77` | 0 to 1: how likely the same plan wins when the forecast is a little off. |
| `reason` | `Shovel tomorrow after 15:00, when the snow stops. …` | One to three sentences, ready for a notification. |
| `current_snow_cm` | `10.0` | Snow on the ground now. |
| `new_snow_next_24h_cm` | `6.0` | Snowfall forecast for the next 24 hours. |

To use the location set in Home Assistant instead of fixed coordinates, replace `resource` with:

```yaml
    resource_template: >-
      https://api.shovelormelt.com/v1/verdict?lat={{ state_attr('zone.home', 'latitude') }}&lon={{ state_attr('zone.home', 'longitude') }}
```

If the API cannot reach the weather service, it answers with an HTTP error, and the sensor becomes `unavailable` until the next poll succeeds.

### Tell it the size of your driveway

The effort is for a 50 m² driveway. Pass `area_m2` (5 to 2000, whole square metres) for yours: `…/v1/verdict?lat=59.33&lon=18.07&area_m2=80`. The setup of a pass stays the same and the shovelling grows with the area, so a bigger driveway takes more minutes, and the plan can change too: it may be better to shovel in more, smaller passes. Both the verdict and `/v1/forecast` take it. A value outside the range makes the API answer 400, and the sensor `unavailable`. With the time from the next section, add it to the same URL: `&area_m2=80`.

### Tell it you shovelled

(With the integration above, use its [button](#tell-it-you-shoveled) instead.) The API assumes nobody has touched the snow. Once you have cleared the driveway, pass `shoveled_at` and it counts only the snow that falls (and melts or freezes) after that. It takes `now` or a time with a UTC offset within the last 72 hours; an older or future time makes the API answer 400, and the sensor `unavailable`.

Keep the time in an [`input_datetime`](https://www.home-assistant.io/integrations/input_datetime/) helper, set by an [`input_button`](https://www.home-assistant.io/integrations/input_button/) you press when you are done (or set the date and time by hand for an earlier pass):

```yaml
input_datetime:
  driveway_shoveled:
    name: "Driveway shovelled"
    has_date: true
    has_time: true

input_button:
  driveway_shoveled_now:
    name: "I shovelled"
    icon: mdi:shovel

automation:
  - alias: "Snow: I shovelled"
    triggers:
      - trigger: state
        entity_id: input_button.driveway_shoveled_now
    actions:
      - action: input_datetime.set_datetime
        target:
          entity_id: input_datetime.driveway_shoveled
        data:
          timestamp: "{{ now().timestamp() }}"
      # Ask again now instead of at the next poll.
      - action: homeassistant.update_entity
        target:
          entity_id: sensor.shovel_or_melt
```

Then template the sensor's URL. The time goes along only while it is under 71 hours old (an hour of margin for clocks that disagree), so the sensor never asks with a time the API refuses:

```yaml
rest:
  - resource_template: >-
      https://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07
      {%- set ts = state_attr('input_datetime.driveway_shoveled', 'timestamp') %}
      {%- if ts and now().timestamp() - ts < 71 * 3600 -%}
        &shoveled_at={{ ts | timestamp_custom('%Y-%m-%dT%H:%M:%SZ', false) }}
      {%- endif %}
    scan_interval: 1800
    sensor:
      # ...as above
```

The verdict echoes `shoveled_at` (`null` without a time); add it to `json_attributes` to see it. With a time, `current_snow_cm` is the snow that came down since, as it lies now. The pass counts from the start of its hour, so snow that fell earlier in that hour counts as fallen since.

### The next shovel time

A [template sensor](https://www.home-assistant.io/integrations/template/) turns the first pass of the plan into a timestamp. Dashboards show it as "in 3 hours", and automations can trigger on it. Add it to `configuration.yaml` next to the `rest:` block:

```yaml
template:
  - sensor:
      - name: "Next shovel time"
        unique_id: shovelormelt_next_shovel
        device_class: timestamp
        icon: mdi:shovel
        state: >-
          {% set plan = state_attr('sensor.shovel_or_melt', 'plan') %}
          {{ plan[0].at if plan else none }}
```

This creates `sensor.next_shovel_time`. It is `unknown` when there is nothing to shovel. The plan's times are on the hour, in the location's time zone.

### Automation: tell me when it is time to shovel

This automation sends a notification when the first pass of the plan is due: when its time comes, or right away when a poll brings a plan that says "now". It sends nothing when the plan is to leave the snow (it melts, or it is not worth it). Replace `notify.mobile_app_my_phone` with your own notifier (Settings → Developer tools → Actions, search for `notify.`).

```yaml
automation:
  - alias: "Snow: tell me when to shovel"
    triggers:
      # The next shovel time has come (or was already here when the plan arrived).
      - trigger: template
        value_template: >-
          {% set at = states('sensor.next_shovel_time') %}
          {{ at not in ['unknown', 'unavailable'] and as_datetime(at) <= now() }}
    conditions:
      # At most one notification every 3 hours.
      - condition: template
        value_template: >-
          {{ this.attributes.last_triggered is none
             or now() - this.attributes.last_triggered > timedelta(hours=3) }}
    actions:
      - action: notify.mobile_app_my_phone
        data:
          title: "Time to shovel"
          message: "{{ state_attr('sensor.shovel_or_melt', 'reason') }}"
```

A template trigger fires when its template turns true. This one is checked every minute (it uses `now()`) and whenever the sensor changes. So:

- A plan that moves (the snow stops later than forecast) moves the notification with it.
- A plan whose first pass is in the current hour notifies right after the poll that brings it. A pass up to 2 hours away already makes the verdict `shovel_now`, but the notification waits for the time itself.
- While the same pass is due, the template stays true, so the polls that follow do not notify again. It fires again once the plan's next pass comes, or after a time with nothing to shovel.

To be told 30 minutes early, compare `as_datetime(at) - timedelta(minutes=30) <= now()` instead.

When the API is unreachable, the sensors become `unavailable` and then come back, which can notify again. The 3-hour condition stops most repeats.

There is no confidence filter on purpose. `confidence` says how likely the same plan (the same number of passes, each within 3 hours) wins when the forecast is a little off. In a long, heavy snowfall it is often low because the best times move around, not because you can skip shovelling. To skip shaky plans anyway, add:

```yaml
      - condition: numeric_state
        entity_id: sensor.shovel_or_melt
        attribute: confidence
        above: 0.6
```

If you put automations in `automations.yaml` (the UI editor's file), leave out the top-level `automation:` key and paste the list item.

### Limits

Each IP may make 20 requests per minute to `/v1/*`. One sensor polling every 30 minutes is nowhere near that. The full API is described in [`openapi.json`](../api/openapi.json), and as a browsable reference at `https://api.shovelormelt.com/docs`. How the plan is made: [engine.md](engine.md).

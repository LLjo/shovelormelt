# Home Assistant

The [public API](../api/openapi.json) is free and needs no key. Home Assistant can poll it with the [RESTful integration](https://www.home-assistant.io/integrations/rest/).

## Sensor

Add this to `configuration.yaml` and replace the coordinates with yours. The API rounds them to 2 decimals (about 1 km) anyway. It refreshes its forecast every 30 minutes, so polling more often than `scan_interval: 1800` gains nothing.

```yaml
rest:
  - resource: "https://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07"
    scan_interval: 1800
    sensor:
      - name: "Shovel or melt"
        unique_id: shovelormelt_verdict
        icon: mdi:snowflake-melt
        # shovel, melt_tonight, melt_soon or no_snow
        value_template: "{{ value_json.verdict }}"
        json_attributes:
          - melt_by
          - confidence
          - reason
          - current_snow_cm
          - new_snow_next_24h_cm
```

This creates `sensor.shovel_or_melt`. Its state is the verdict. The attributes are:

| Attribute | Example | Meaning |
| --- | --- | --- |
| `melt_by` | `2026-12-10T23:00:00+01:00` | From this hour on, the snow stays below 1 cm. `null` for `shovel` and `no_snow`. |
| `confidence` | `0.82` | 0 to 1. |
| `reason` | `7 cm on the ground. The thaw (high +1 °C) is too weak: …` | One or two sentences, ready for a notification. |
| `current_snow_cm` | `7.0` | Snow on the ground now. |
| `new_snow_next_24h_cm` | `0.7` | Snowfall forecast for the next 24 hours. |

To use the location set in Home Assistant instead of fixed coordinates, replace `resource` with:

```yaml
    resource_template: >-
      https://api.shovelormelt.com/v1/verdict?lat={{ state_attr('zone.home', 'latitude') }}&lon={{ state_attr('zone.home', 'longitude') }}
```

If the API cannot reach the weather service, it answers with an HTTP error, and the sensor becomes `unavailable` until the next poll succeeds.

## Automation: tell me only when I need to shovel

This automation sends a notification when the verdict changes to `shovel`, and nothing for any other verdict. Replace `notify.mobile_app_my_phone` with your own notifier (Settings → Developer tools → Actions, search for `notify.`).

```yaml
automation:
  - alias: "Snow: notify me only if I need to shovel"
    triggers:
      - trigger: state
        entity_id: sensor.shovel_or_melt
        to: "shovel"
    conditions:
      # Skip a shaky verdict.
      - condition: numeric_state
        entity_id: sensor.shovel_or_melt
        attribute: confidence
        above: 0.6
    actions:
      - action: notify.mobile_app_my_phone
        data:
          title: "Time to shovel"
          message: "{{ state_attr('sensor.shovel_or_melt', 'reason') }}"
```

`to: "shovel"` fires once, when the verdict changes to `shovel`. A verdict that stays `shovel` over several polls does not notify again. Coming back from `unavailable` counts as a change, though, so you can get a second notification after an outage.

If you put automations in `automations.yaml` (the UI editor's file), leave out the top-level `automation:` key and paste the list item.

## Limits

Each IP may make 60 requests per minute to `/v1/*`. One sensor polling every 30 minutes is nowhere near that. The full API is described in [`openapi.json`](../api/openapi.json), and as a browsable reference at `https://api.shovelormelt.com/docs`.

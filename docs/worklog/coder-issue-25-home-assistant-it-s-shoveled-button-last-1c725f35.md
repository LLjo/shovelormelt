# Issue #25: Home Assistant "It's shoveled" button + last-shoveled time

## Done

- `coordinator.py`: keeps `shoveled_at` per config entry in a `Store` (`shovelormelt.<entry_id>`),
  loaded in `_async_setup` before the first poll, so it is sent from the first request after a
  restart. `async_set_shoveled(at)` clamps a future time to now, saves, polls at once and tells the
  entities (a failed poll does not). `shoveled_at` reads as `None` once the time is 72 h - 5 min old
  (the margin keeps a slightly fast API clock from answering 400 `invalid_shoveled_at`); the next poll
  forgets it in the store too. Removing the entry removes the store (`async_remove_entry`).
- `api.py`: `async_get_verdict(..., shoveled_at=None)` sends `shoveled_at` as UTC `...Z`; absent when
  unset, so the request is as before.
- `button.py` ("Mark as shoveled", `mdi:shovel`), `datetime.py` ("Last shoveled"): both on a
  `ShovelOrMeltLocalEntity` that stays available while the API is down (the time is kept here).
- Service `shovelormelt.mark_shoveled` (`time` optional, now by default) is an entity service
  registered by the datetime platform, so entity, device and area targets work as in core.
  `services.yaml`, strings, translations, icons. hassfest rejects a `device` filter on `target`, so
  `services.yaml` filters on the entity only; a device target still works at runtime.
- Docs: `docs/home-assistant.md` (entities, "Tell it you shoveled", dashboard card), README line.
- Tests: `test_shoveled.py` (14): button, set earlier, zone, future clamp, stale on set / on poll /
  on reload, restart, two entries, entry removal, service (entity, device, bad time), API down.

## Checked

- `pytest tests/components/shovelormelt`: 64 pass (HA 2026.10.4, Python 3.14); ruff clean.
- hassfest at the 2026.10.4 tag: 0 invalid.
- Not run: the HACS action (Docker); a live HA with the frontend.

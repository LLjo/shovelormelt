"""Tests for the "Mark as shoveled" button, "Last shoveled", the service and persistence."""

from __future__ import annotations

from datetime import timedelta
from http import HTTPStatus
from typing import Any

from freezegun.api import FrozenDateTimeFactory
from homeassistant.components.button import DOMAIN as BUTTON_DOMAIN, SERVICE_PRESS
from homeassistant.components.datetime import (
    ATTR_DATETIME,
    DOMAIN as DATETIME_DOMAIN,
    SERVICE_SET_VALUE,
)
from homeassistant.config_entries import ConfigEntryState
from homeassistant.const import ATTR_ENTITY_ID, STATE_UNAVAILABLE, STATE_UNKNOWN
from homeassistant.core import HomeAssistant
from homeassistant.helpers import device_registry as dr
import pytest
from pytest_homeassistant_custom_component.common import MockConfigEntry
from pytest_homeassistant_custom_component.test_util.aiohttp import AiohttpClientMocker
import voluptuous as vol

from custom_components.shovelormelt.const import (
    API_URL,
    ATTR_TIME,
    DOMAIN,
    SERVICE_MARK_SHOVELED,
)

from .conftest import ENTRY_DATA, NOW

PREFIX = "shovel_or_melt_home"
BUTTON = f"button.{PREFIX}_mark_as_shoveled"
LAST_SHOVELED = f"datetime.{PREFIX}_last_shoveled"
VERDICT = f"sensor.{PREFIX}_verdict"

# NOW is 17:00 UTC.
SHOVELED_AT = "2026-12-10T08:00:00+00:00"

pytestmark = pytest.mark.freeze_time(NOW)


async def _setup(hass: HomeAssistant, entry: MockConfigEntry) -> None:
    assert await hass.config_entries.async_setup(entry.entry_id)
    await hass.async_block_till_done()


def _shoveled_at(mock: AiohttpClientMocker) -> list[str | None]:
    """The `shoveled_at` of each request, in order."""
    return [url.query.get("shoveled_at") for _, url, _, _ in mock.mock_calls]


async def _set_last_shoveled(hass: HomeAssistant, value: str) -> None:
    await hass.services.async_call(
        DATETIME_DOMAIN,
        SERVICE_SET_VALUE,
        {ATTR_ENTITY_ID: LAST_SHOVELED, ATTR_DATETIME: value},
        blocking=True,
    )


async def test_nothing_shoveled_yet(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """Without a time, the API is asked without one and "Last shoveled" is unknown."""
    await _setup(hass, config_entry)

    assert hass.states.get(LAST_SHOVELED).state == STATE_UNKNOWN
    assert hass.states.get(BUTTON).state == STATE_UNKNOWN  # never pressed
    assert _shoveled_at(mock_api) == [None]


async def test_button_marks_now_and_refreshes(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
) -> None:
    """Pressing the button sets the time to now, asks again at once, and the verdict follows."""
    aioclient_mock.get(API_URL, json=verdict)
    await _setup(hass, config_entry)
    assert hass.states.get(VERDICT).state == "shovel_twice"

    aioclient_mock.clear_requests()
    aioclient_mock.get(
        API_URL,
        json={**verdict, "verdict": "no_snow", "plan": [], "current_snow_cm": 0.0},
    )
    await hass.services.async_call(
        BUTTON_DOMAIN, SERVICE_PRESS, {ATTR_ENTITY_ID: BUTTON}, blocking=True
    )

    assert hass.states.get(LAST_SHOVELED).state == "2026-12-10T17:00:00+00:00"
    assert _shoveled_at(aioclient_mock) == ["2026-12-10T17:00:00Z"]
    assert hass.states.get(VERDICT).state == "no_snow"
    assert hass.states.get(f"sensor.{PREFIX}_snow_on_the_ground").state == "0.0"


async def test_set_an_earlier_time(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    verdict: dict[str, Any],
) -> None:
    """An earlier time ("Earlier...") is kept and sent to the API."""
    await _setup(hass, config_entry)
    mock_api.clear_requests()
    mock_api.get(API_URL, json=verdict)

    await _set_last_shoveled(hass, SHOVELED_AT)

    assert hass.states.get(LAST_SHOVELED).state == SHOVELED_AT
    assert _shoveled_at(mock_api) == ["2026-12-10T08:00:00Z"]


async def test_a_time_in_another_zone_is_sent_as_utc(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """The time keeps its instant."""
    await _setup(hass, config_entry)

    await _set_last_shoveled(hass, "2026-12-10T09:00:00+01:00")

    assert hass.states.get(LAST_SHOVELED).state == SHOVELED_AT
    assert _shoveled_at(mock_api)[-1] == "2026-12-10T08:00:00Z"


async def test_a_future_time_is_clamped_to_now(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """Nobody has shoveled tomorrow: the time becomes now."""
    await _setup(hass, config_entry)

    await _set_last_shoveled(hass, "2026-12-11T08:00:00+00:00")

    assert hass.states.get(LAST_SHOVELED).state == "2026-12-10T17:00:00+00:00"
    assert _shoveled_at(mock_api)[-1] == "2026-12-10T17:00:00Z"


async def test_a_stale_time_clears(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    freezer: FrozenDateTimeFactory,
) -> None:
    """Older than the 72 hours the API takes: unknown, and not sent."""
    await _setup(hass, config_entry)

    # Setting one: nothing is kept, nothing is sent.
    await _set_last_shoveled(hass, "2026-12-07T08:00:00+00:00")
    assert hass.states.get(LAST_SHOVELED).state == STATE_UNKNOWN
    assert _shoveled_at(mock_api)[-1] is None

    # One that ages out between polls: the next poll clears it and does not send it.
    await _set_last_shoveled(hass, "2026-12-08T00:00:00+00:00")
    assert hass.states.get(LAST_SHOVELED).state == "2026-12-08T00:00:00+00:00"
    assert _shoveled_at(mock_api)[-1] == "2026-12-08T00:00:00Z"

    freezer.tick(timedelta(days=2))
    await hass.config_entries.async_reload(config_entry.entry_id)
    await hass.async_block_till_done()
    assert hass.states.get(LAST_SHOVELED).state == STATE_UNKNOWN
    assert _shoveled_at(mock_api)[-1] is None


async def test_the_time_ages_out_at_the_next_poll(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    freezer: FrozenDateTimeFactory,
    hass_storage: dict[str, Any],
) -> None:
    """A poll after the time is too old does not send it, and forgets it."""
    await _setup(hass, config_entry)
    await _set_last_shoveled(hass, "2026-12-08T00:00:00+00:00")  # 65 hours ago
    assert _shoveled_at(mock_api)[-1] == "2026-12-08T00:00:00Z"

    freezer.tick(timedelta(hours=8))  # 73 hours
    await config_entry.runtime_data.async_refresh()
    await hass.async_block_till_done()

    assert _shoveled_at(mock_api)[-1] is None
    assert hass.states.get(LAST_SHOVELED).state == STATE_UNKNOWN
    key = f"{DOMAIN}.{config_entry.entry_id}"
    assert hass_storage[key]["data"] == {"shoveled_at": None}


async def test_it_survives_a_restart(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    hass_storage: dict[str, Any],
) -> None:
    """The time is stored, and the first poll after a restart sends it."""
    aioclient_mock.get(API_URL, json=verdict)
    await _setup(hass, config_entry)
    await _set_last_shoveled(hass, SHOVELED_AT)
    assert hass_storage[f"{DOMAIN}.{config_entry.entry_id}"]["data"] == {
        "shoveled_at": SHOVELED_AT
    }

    assert await hass.config_entries.async_unload(config_entry.entry_id)
    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, json=verdict)
    # A restart builds the coordinator anew: only the stored time is left.
    await _setup(hass, config_entry)

    assert config_entry.state is ConfigEntryState.LOADED
    assert hass.states.get(LAST_SHOVELED).state == SHOVELED_AT
    assert _shoveled_at(aioclient_mock) == ["2026-12-10T08:00:00Z"]


async def test_each_location_keeps_its_own_time(
    hass: HomeAssistant, mock_api: AiohttpClientMocker
) -> None:
    """Two entries, two stored times."""
    first = MockConfigEntry(domain=DOMAIN, title="Home", data=ENTRY_DATA, unique_id="a")
    second = MockConfigEntry(
        domain=DOMAIN,
        title="Cabin",
        data={**ENTRY_DATA, "latitude": 61.0, "longitude": 16.0},
        unique_id="b",
    )
    for entry in (first, second):
        entry.add_to_hass(hass)
        await _setup(hass, entry)

    await _set_last_shoveled(hass, SHOVELED_AT)

    assert hass.states.get(LAST_SHOVELED).state == SHOVELED_AT
    assert hass.states.get("datetime.shovel_or_melt_cabin_last_shoveled").state == (
        STATE_UNKNOWN
    )


async def test_removing_the_entry_forgets_the_time(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    hass_storage: dict[str, Any],
) -> None:
    """The stored time goes with the location."""
    await _setup(hass, config_entry)
    await _set_last_shoveled(hass, SHOVELED_AT)
    key = f"{DOMAIN}.{config_entry.entry_id}"
    assert key in hass_storage

    assert await hass.config_entries.async_remove(config_entry.entry_id)

    assert key not in hass_storage


async def test_service_marks_now(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """Without a time the service means now."""
    await _setup(hass, config_entry)

    await hass.services.async_call(
        DOMAIN,
        SERVICE_MARK_SHOVELED,
        {ATTR_ENTITY_ID: LAST_SHOVELED},
        blocking=True,
    )

    assert hass.states.get(LAST_SHOVELED).state == "2026-12-10T17:00:00+00:00"
    assert _shoveled_at(mock_api)[-1] == "2026-12-10T17:00:00Z"


async def test_service_with_a_time_for_a_device(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    device_registry: dr.DeviceRegistry,
) -> None:
    """The service takes a time and a device as the target."""
    await _setup(hass, config_entry)
    [device] = dr.async_entries_for_config_entry(device_registry, config_entry.entry_id)

    await hass.services.async_call(
        DOMAIN,
        SERVICE_MARK_SHOVELED,
        {"device_id": device.id, ATTR_TIME: "2026-12-10 06:00:00"},
        blocking=True,
    )

    # A time without an offset is read in HA's time zone, US/Pacific in the tests (UTC-8).
    assert hass.states.get(LAST_SHOVELED).state == "2026-12-10T14:00:00+00:00"
    assert _shoveled_at(mock_api)[-1] == "2026-12-10T14:00:00Z"


async def test_service_rejects_a_bad_time(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """Not a time: refused, nothing changes."""
    await _setup(hass, config_entry)

    with pytest.raises(vol.Invalid, match="time"):
        await hass.services.async_call(
            DOMAIN,
            SERVICE_MARK_SHOVELED,
            {ATTR_ENTITY_ID: LAST_SHOVELED, ATTR_TIME: "yesterday"},
            blocking=True,
        )

    assert hass.states.get(LAST_SHOVELED).state == STATE_UNKNOWN


async def test_works_while_the_api_is_down(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
) -> None:
    """The time is kept here: the entities stay available when the poll fails."""
    aioclient_mock.get(API_URL, json=verdict)
    await _setup(hass, config_entry)

    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, status=HTTPStatus.BAD_GATEWAY)
    await hass.services.async_call(
        BUTTON_DOMAIN, SERVICE_PRESS, {ATTR_ENTITY_ID: BUTTON}, blocking=True
    )

    assert hass.states.get(VERDICT).state == STATE_UNAVAILABLE
    assert hass.states.get(BUTTON).state != STATE_UNAVAILABLE
    assert hass.states.get(LAST_SHOVELED).state == "2026-12-10T17:00:00+00:00"

"""Tests for the entities' states, from the fixture response."""

from __future__ import annotations

from typing import Any

from freezegun.api import FrozenDateTimeFactory
from homeassistant.const import ATTR_ATTRIBUTION, STATE_OFF, STATE_ON, STATE_UNKNOWN
from homeassistant.core import HomeAssistant
from homeassistant.helpers import device_registry as dr, entity_registry as er
import pytest
from pytest_homeassistant_custom_component.common import MockConfigEntry
from pytest_homeassistant_custom_component.test_util.aiohttp import AiohttpClientMocker

from custom_components.shovelormelt.const import API_URL, DOMAIN

from .conftest import NOW

PREFIX = "shovel_or_melt_home"


async def _setup(hass: HomeAssistant, entry: MockConfigEntry) -> None:
    assert await hass.config_entries.async_setup(entry.entry_id)
    await hass.async_block_till_done()


@pytest.mark.freeze_time(NOW)
async def test_states_from_the_fixture(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    verdict: dict[str, Any],
) -> None:
    """Each entity shows its part of the verdict."""
    await _setup(hass, config_entry)

    state = hass.states.get(f"sensor.{PREFIX}_verdict")
    assert state.state == "shovel_twice"
    assert state.attributes["device_class"] == "enum"
    assert state.attributes["options"] == [
        "no_snow",
        "no_need",
        "skip_it_melts",
        "shovel_now",
        "shovel_later",
        "shovel_twice",
    ]
    assert state.attributes["reason"] == verdict["reason"]
    assert state.attributes["plan"] == verdict["plan"]
    assert state.attributes["melt_by"] is None
    assert state.attributes["confidence"] == 0.97
    assert state.attributes[ATTR_ATTRIBUTION] == "Weather data by Open-Meteo"

    state = hass.states.get(f"sensor.{PREFIX}_next_shovel_time")
    assert state.state == "2026-12-10T21:00:00+00:00"
    assert state.attributes["device_class"] == "timestamp"

    state = hass.states.get(f"sensor.{PREFIX}_snow_on_the_ground")
    assert state.state == "4.2"
    assert state.attributes["unit_of_measurement"] == "cm"

    state = hass.states.get(f"sensor.{PREFIX}_new_snow_next_24h")
    assert state.state == "6.0"
    assert state.attributes["unit_of_measurement"] == "cm"

    state = hass.states.get(f"sensor.{PREFIX}_confidence")
    assert state.state == "97"
    assert state.attributes["unit_of_measurement"] == "%"

    # The first pass is 4 hours away.
    assert hass.states.get(f"binary_sensor.{PREFIX}_shovel_needed").state == STATE_ON


@pytest.mark.freeze_time(NOW)
async def test_one_device_with_all_entities(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    device_registry: dr.DeviceRegistry,
    entity_registry: er.EntityRegistry,
) -> None:
    """The location is one service device, "Shovel or Melt <name>", holding eight entities."""
    await _setup(hass, config_entry)

    [device] = dr.async_entries_for_config_entry(device_registry, config_entry.entry_id)
    assert device.identifiers == {(DOMAIN, config_entry.entry_id)}
    assert device.name == "Shovel or Melt Home"
    assert device.manufacturer == "Shovel or Melt"
    assert device.entry_type is dr.DeviceEntryType.SERVICE

    entities = er.async_entries_for_device(entity_registry, device.id)
    assert sorted(e.entity_id for e in entities) == [
        f"binary_sensor.{PREFIX}_shovel_needed",
        f"button.{PREFIX}_mark_as_shoveled",
        f"datetime.{PREFIX}_last_shoveled",
        f"sensor.{PREFIX}_confidence",
        f"sensor.{PREFIX}_new_snow_next_24h",
        f"sensor.{PREFIX}_next_shovel_time",
        f"sensor.{PREFIX}_snow_on_the_ground",
        f"sensor.{PREFIX}_verdict",
    ]


@pytest.mark.freeze_time(NOW)
async def test_nothing_to_shovel(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
) -> None:
    """With an empty plan, the next shovel time is unknown and no shovel is needed."""
    aioclient_mock.get(
        API_URL,
        json={
            **verdict,
            "verdict": "skip_it_melts",
            "plan": [],
            "melt_by": "2026-12-11T13:00:00+01:00",
            "confidence": 0.5,
        },
    )
    await _setup(hass, config_entry)

    state = hass.states.get(f"sensor.{PREFIX}_verdict")
    assert state.state == "skip_it_melts"
    assert state.attributes["plan"] == []
    assert state.attributes["melt_by"] == "2026-12-11T13:00:00+01:00"
    assert hass.states.get(f"sensor.{PREFIX}_next_shovel_time").state == STATE_UNKNOWN
    assert hass.states.get(f"sensor.{PREFIX}_confidence").state == "50"
    assert hass.states.get(f"binary_sensor.{PREFIX}_shovel_needed").state == STATE_OFF


@pytest.mark.parametrize(
    ("now", "needed"),
    [
        # The pass at 13:00 UTC tomorrow is 20 hours away.
        ("2026-12-10T17:00:00+00:00", STATE_OFF),
        # 12 hours away.
        ("2026-12-11T01:00:00+00:00", STATE_ON),
        # Its hour has started: the current hour means now.
        ("2026-12-11T13:30:00+00:00", STATE_ON),
    ],
)
async def test_shovel_needed_within_12_hours(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    freezer: FrozenDateTimeFactory,
    now: str,
    needed: str,
) -> None:
    """The binary sensor turns on when a planned pass is 12 hours away or less."""
    freezer.move_to(now)
    aioclient_mock.get(API_URL, json={**verdict, "plan": verdict["plan"][1:]})
    await _setup(hass, config_entry)

    assert hass.states.get(f"binary_sensor.{PREFIX}_shovel_needed").state == needed

"""Tests for setting up an entry and polling the API."""

from __future__ import annotations

from datetime import timedelta
from http import HTTPStatus
import json
from typing import Any

from freezegun.api import FrozenDateTimeFactory
from homeassistant.config_entries import ConfigEntryState
from homeassistant.const import STATE_UNAVAILABLE
from homeassistant.core import HomeAssistant
import pytest
from pytest_homeassistant_custom_component.common import (
    MockConfigEntry,
    async_fire_time_changed,
)
from pytest_homeassistant_custom_component.test_util.aiohttp import AiohttpClientMocker

from custom_components.shovelormelt.const import API_URL

from .conftest import NOW

VERDICT = "sensor.shovel_or_melt_home_verdict"

pytestmark = pytest.mark.freeze_time(NOW)


async def _poll(
    hass: HomeAssistant, freezer: FrozenDateTimeFactory, minutes: int
) -> None:
    freezer.tick(timedelta(minutes=minutes))
    async_fire_time_changed(hass)
    await hass.async_block_till_done()


async def test_setup_and_unload(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """An entry polls once on setup, with its rounded location and area, and unloads."""
    assert await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()

    assert config_entry.state is ConfigEntryState.LOADED
    assert [url.query for _, url, _, _ in mock_api.mock_calls] == [
        {"lat": "59.33", "lon": "18.07", "area_m2": "50"}
    ]
    assert hass.states.get(VERDICT).state == "shovel_twice"

    assert await hass.config_entries.async_unload(config_entry.entry_id)
    assert config_entry.state is ConfigEntryState.NOT_LOADED


@pytest.mark.parametrize(
    "response",
    [
        {
            "status": HTTPStatus.BAD_GATEWAY,
            "json": {"error": "upstream_invalid", "message": "x"},
        },
        {
            "status": HTTPStatus.TOO_MANY_REQUESTS,
            "json": {"error": "rate_limited", "message": "x"},
        },
        {"status": HTTPStatus.OK, "text": "<html>not json</html>"},
        {"exc": TimeoutError()},
    ],
)
async def test_setup_retries_when_the_api_fails(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    response: dict[str, Any],
) -> None:
    """With no first verdict, setup is retried later instead of failing for good."""
    aioclient_mock.get(API_URL, **response)

    await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()

    assert config_entry.state is ConfigEntryState.SETUP_RETRY


async def test_polls_every_30_minutes_and_recovers(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    freezer: FrozenDateTimeFactory,
) -> None:
    """A failed poll makes the entities unavailable until the next one succeeds."""
    aioclient_mock.get(API_URL, json=verdict)
    assert await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()

    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, status=HTTPStatus.BAD_GATEWAY)
    await _poll(hass, freezer, 29)
    assert aioclient_mock.call_count == 0
    await _poll(hass, freezer, 1)
    assert aioclient_mock.call_count == 1
    assert hass.states.get(VERDICT).state == STATE_UNAVAILABLE

    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, json={**verdict, "verdict": "no_snow", "plan": []})
    await _poll(hass, freezer, 30)
    assert aioclient_mock.call_count == 1
    assert hass.states.get(VERDICT).state == "no_snow"


async def test_429_waits_for_retry_after(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    freezer: FrozenDateTimeFactory,
) -> None:
    """After a 429, no request goes out before Retry-After, even on a manual refresh."""
    aioclient_mock.get(API_URL, json=verdict)
    assert await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()
    coordinator = config_entry.runtime_data

    aioclient_mock.clear_requests()
    # forecast_stale: no forecast for now, ask again in an hour.
    aioclient_mock.get(
        API_URL,
        status=HTTPStatus.SERVICE_UNAVAILABLE,
        json={"error": "forecast_stale", "message": "x"},
        headers={"Retry-After": "3600"},
    )
    await _poll(hass, freezer, 30)
    assert aioclient_mock.call_count == 1
    assert not coordinator.last_update_success

    # The regular poll 30 minutes later, and a refresh asked for by hand, stay quiet.
    await _poll(hass, freezer, 30)
    await coordinator.async_refresh()
    assert aioclient_mock.call_count == 1

    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, json=verdict)
    await _poll(hass, freezer, 30)
    assert aioclient_mock.call_count == 1
    assert coordinator.last_update_success


async def test_429_without_retry_after_waits_a_minute(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    freezer: FrozenDateTimeFactory,
) -> None:
    """A 429 without a usable Retry-After blocks requests for 60 seconds."""
    aioclient_mock.get(API_URL, json=verdict)
    assert await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()
    coordinator = config_entry.runtime_data

    aioclient_mock.clear_requests()
    aioclient_mock.get(
        API_URL,
        status=HTTPStatus.TOO_MANY_REQUESTS,
        json={"error": "rate_limited", "message": "x"},
        headers={"Retry-After": "soon"},
    )
    await coordinator.async_refresh()
    freezer.tick(timedelta(seconds=59))
    await coordinator.async_refresh()
    assert aioclient_mock.call_count == 1

    freezer.tick(timedelta(seconds=1))
    await coordinator.async_refresh()
    assert aioclient_mock.call_count == 2


async def test_retry_after_is_capped_at_a_day(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    freezer: FrozenDateTimeFactory,
) -> None:
    """An absurd Retry-After fails the poll as usual and blocks requests for a day at most."""
    aioclient_mock.get(API_URL, json=verdict)
    assert await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()
    coordinator = config_entry.runtime_data

    aioclient_mock.clear_requests()
    aioclient_mock.get(
        API_URL,
        status=HTTPStatus.TOO_MANY_REQUESTS,
        json={"error": "rate_limited", "message": "x"},
        headers={"Retry-After": "900000000000"},
    )
    await coordinator.async_refresh()
    assert not coordinator.last_update_success

    freezer.tick(timedelta(hours=23, minutes=59))
    await coordinator.async_refresh()
    assert aioclient_mock.call_count == 1

    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, json=verdict)
    freezer.tick(timedelta(minutes=1))
    await coordinator.async_refresh()
    assert aioclient_mock.call_count == 1
    assert coordinator.last_update_success


@pytest.mark.parametrize(
    "change",
    [
        {"confidence": float("nan")},
        {"confidence": float("inf")},
        {"current_snow_cm": "4"},
        {"new_snow_next_24h_cm": None},
        {"melt_by": "garbage"},
        {"melt_by": "2026-12-11T13:00:00"},
        {"reason": None},
        {"plan": [{"at": "2026-12-10T22:00:00"}]},
        {"plan": [{"at": None}]},
        {"plan": "soon"},
    ],
)
async def test_malformed_body_fails_the_poll(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    change: dict[str, Any],
) -> None:
    """A body that is not a verdict (non-finite numbers, times without an offset) is refused."""
    aioclient_mock.get(API_URL, text=json.dumps({**verdict, **change}))

    await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()

    assert config_entry.state is ConfigEntryState.SETUP_RETRY

"""Fixtures for the Shovel or Melt tests."""

from __future__ import annotations

from typing import Any

from homeassistant.const import CONF_LATITUDE, CONF_LONGITUDE, CONF_NAME
from homeassistant.core import HomeAssistant
import pytest
from pytest_homeassistant_custom_component.common import (
    MockConfigEntry,
    load_json_object_fixture,
)
from pytest_homeassistant_custom_component.test_util.aiohttp import AiohttpClientMocker

from custom_components.shovelormelt.const import API_URL, CONF_AREA_M2, DOMAIN

# The fixture's "now": its plan has passes at 21:00 UTC today and 13:00 UTC tomorrow.
NOW = "2026-12-10T17:00:00+00:00"

ENTRY_DATA = {
    CONF_NAME: "Home",
    CONF_LATITUDE: 59.3293,
    CONF_LONGITUDE: 18.0686,
    CONF_AREA_M2: 50,
}


@pytest.fixture(autouse=True)
def auto_enable_custom_integrations(enable_custom_integrations: None) -> None:
    """Load custom_components/shovelormelt."""


@pytest.fixture
def verdict() -> dict[str, Any]:
    """A /v1/verdict body with a two-pass plan."""
    return load_json_object_fixture("verdict.json")


@pytest.fixture
def mock_api(
    aioclient_mock: AiohttpClientMocker, verdict: dict[str, Any]
) -> AiohttpClientMocker:
    """The API answers every location with the fixture verdict."""
    aioclient_mock.get(API_URL, json=verdict)
    return aioclient_mock


@pytest.fixture
def config_entry(hass: HomeAssistant) -> MockConfigEntry:
    """A location set up for Home."""
    entry = MockConfigEntry(
        domain=DOMAIN,
        title="Home",
        data=ENTRY_DATA,
        unique_id="59.33_18.07",
    )
    entry.add_to_hass(hass)
    return entry

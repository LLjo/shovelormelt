"""Tests for the config flow and the options flow."""

from __future__ import annotations

from http import HTTPStatus
from typing import Any

import aiohttp
from homeassistant.config_entries import SOURCE_USER
from homeassistant.const import CONF_LATITUDE, CONF_LONGITUDE, CONF_NAME
from homeassistant.core import HomeAssistant
from homeassistant.data_entry_flow import FlowResultType, InvalidData
from homeassistant.setup import async_setup_component
import pytest
from pytest_homeassistant_custom_component.common import MockConfigEntry
from pytest_homeassistant_custom_component.test_util.aiohttp import AiohttpClientMocker
from pytest_homeassistant_custom_component.typing import ClientSessionGenerator
import voluptuous as vol

from custom_components.shovelormelt.const import API_URL, CONF_AREA_M2, DOMAIN

from .conftest import ENTRY_DATA

USER_INPUT = {
    CONF_NAME: "Cabin",
    CONF_LATITUDE: 61.3489,
    CONF_LONGITUDE: 16.3946,
    CONF_AREA_M2: 80,
}


def _suggested(result: dict[str, Any]) -> dict[str, Any]:
    """The values the form starts with, by field."""
    values = {}
    for key in result["data_schema"].schema:
        if (description := key.description) and "suggested_value" in description:
            values[str(key)] = description["suggested_value"]
        elif key.default is not vol.UNDEFINED:
            values[str(key)] = key.default()
    return values


async def test_form_defaults_to_home(hass: HomeAssistant) -> None:
    """The form starts at Home Assistant's home location and a 50 m² driveway."""
    hass.config.location_name = "Villa"
    hass.config.latitude = 59.3293
    hass.config.longitude = 18.0686

    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": SOURCE_USER}
    )

    assert result["type"] is FlowResultType.FORM
    assert result["step_id"] == "user"
    assert result["errors"] == {}
    assert _suggested(result) == {
        CONF_NAME: "Villa",
        CONF_LATITUDE: 59.3293,
        CONF_LONGITUDE: 18.0686,
        CONF_AREA_M2: 50,
    }


async def test_form_serializes_for_the_frontend(
    hass: HomeAssistant, hass_client: ClientSessionGenerator
) -> None:
    """The form reaches the UI as number boxes with their ranges."""
    assert await async_setup_component(hass, "config", {})
    client = await hass_client()

    response = await client.post(
        "/api/config/config_entries/flow", json={"handler": DOMAIN}
    )

    assert response.status == HTTPStatus.OK
    fields = {f["name"]: f for f in (await response.json())["data_schema"]}
    assert list(fields) == [CONF_NAME, CONF_LATITUDE, CONF_LONGITUDE, CONF_AREA_M2]
    assert fields[CONF_LATITUDE]["selector"]["number"]["max"] == 90
    assert fields[CONF_AREA_M2]["selector"]["number"]["min"] == 5
    assert fields[CONF_AREA_M2]["description"] == {"suggested_value": 50}


async def test_create_entry(hass: HomeAssistant, mock_api: AiohttpClientMocker) -> None:
    """A location the API answers for becomes an entry, checked with one request."""
    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": SOURCE_USER}
    )
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"], {**USER_INPUT, CONF_AREA_M2: 80.4}
    )

    assert result["type"] is FlowResultType.CREATE_ENTRY
    assert result["title"] == "Cabin"
    assert result["data"] == USER_INPUT
    assert result["result"].unique_id == "61.35_16.39"
    # The validation request, and the first poll of the entry it set up.
    _, url, _, _ = mock_api.mock_calls[0]
    assert url.query == {"lat": "61.35", "lon": "16.39", "area_m2": "80"}
    assert hass.states.get("sensor.shovel_or_melt_cabin_verdict") is not None


async def test_duplicate_location_aborts(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """The same location to 2 decimals is set up once, without asking the API."""
    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": SOURCE_USER}
    )
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"],
        {**ENTRY_DATA, CONF_NAME: "Again", CONF_LATITUDE: 59.331, CONF_AREA_M2: 120},
    )

    assert result["type"] is FlowResultType.ABORT
    assert result["reason"] == "already_configured"
    assert mock_api.call_count == 0


@pytest.mark.parametrize(
    ("response", "errors"),
    [
        (
            {
                "status": HTTPStatus.BAD_REQUEST,
                "json": {"error": "invalid_coordinates", "message": "lat"},
            },
            {"base": "invalid_location"},
        ),
        (
            {
                "status": HTTPStatus.BAD_REQUEST,
                "json": {"error": "invalid_area", "message": "area_m2"},
            },
            {CONF_AREA_M2: "invalid_area"},
        ),
        (
            {
                "status": HTTPStatus.TOO_MANY_REQUESTS,
                "json": {"error": "rate_limited", "message": "slow down"},
                "headers": {"Retry-After": "30"},
            },
            {"base": "rate_limited"},
        ),
        (
            {
                "status": HTTPStatus.BAD_GATEWAY,
                "json": {"error": "upstream_unavailable", "message": "x"},
            },
            {"base": "cannot_connect"},
        ),
        ({"exc": aiohttp.ClientConnectionError()}, {"base": "cannot_connect"}),
        ({"exc": TimeoutError()}, {"base": "cannot_connect"}),
        ({"json": {"verdict": "maybe"}}, {"base": "cannot_connect"}),
    ],
)
async def test_validation_errors_then_recover(
    hass: HomeAssistant,
    aioclient_mock: AiohttpClientMocker,
    verdict: dict[str, Any],
    response: dict[str, Any],
    errors: dict[str, str],
) -> None:
    """An API error shows on the form with what was typed, and a retry can succeed."""
    aioclient_mock.get(API_URL, **response)
    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": SOURCE_USER}
    )
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"], USER_INPUT
    )

    assert result["type"] is FlowResultType.FORM
    assert result["errors"] == errors
    assert _suggested(result)[CONF_LATITUDE] == USER_INPUT[CONF_LATITUDE]

    aioclient_mock.clear_requests()
    aioclient_mock.get(API_URL, json=verdict)
    result = await hass.config_entries.flow.async_configure(
        result["flow_id"], USER_INPUT
    )
    assert result["type"] is FlowResultType.CREATE_ENTRY


@pytest.mark.parametrize(
    "bad_input",
    [
        {CONF_LATITUDE: 91},
        {CONF_LONGITUDE: -181},
        {CONF_AREA_M2: 4},
        {CONF_AREA_M2: 2001},
    ],
)
async def test_out_of_range_is_refused_by_the_form(
    hass: HomeAssistant, mock_api: AiohttpClientMocker, bad_input: dict[str, Any]
) -> None:
    """Coordinates and areas the API would refuse do not get past the form."""
    result = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": SOURCE_USER}
    )
    with pytest.raises(InvalidData):
        await hass.config_entries.flow.async_configure(
            result["flow_id"], {**USER_INPUT, **bad_input}
        )
    assert mock_api.call_count == 0


async def test_options_change_area_and_location(
    hass: HomeAssistant,
    config_entry: MockConfigEntry,
    mock_api: AiohttpClientMocker,
    verdict: dict[str, Any],
) -> None:
    """The options start from the entry, and new ones reload it with a new unique_id."""
    assert await hass.config_entries.async_setup(config_entry.entry_id)
    await hass.async_block_till_done()

    result = await hass.config_entries.options.async_init(config_entry.entry_id)
    assert result["type"] is FlowResultType.FORM
    assert _suggested(result) == {
        CONF_LATITUDE: 59.3293,
        CONF_LONGITUDE: 18.0686,
        CONF_AREA_M2: 50,
    }

    mock_api.clear_requests()
    mock_api.get(API_URL, json=verdict)
    result = await hass.config_entries.options.async_configure(
        result["flow_id"],
        {CONF_LATITUDE: 59.8586, CONF_LONGITUDE: 17.6389, CONF_AREA_M2: 120},
    )
    await hass.async_block_till_done()

    assert result["type"] is FlowResultType.CREATE_ENTRY
    assert config_entry.options == {
        CONF_LATITUDE: 59.8586,
        CONF_LONGITUDE: 17.6389,
        CONF_AREA_M2: 120,
    }
    assert config_entry.unique_id == "59.86_17.64"
    # The validation request, then the reloaded entry's first poll, both with the new settings.
    assert [url.query for _, url, _, _ in mock_api.mock_calls] == [
        {"lat": "59.86", "lon": "17.64", "area_m2": "120"}
    ] * 2


async def test_options_refuse_another_entrys_location(
    hass: HomeAssistant, config_entry: MockConfigEntry, mock_api: AiohttpClientMocker
) -> None:
    """Moving an entry onto another entry's location is an error, not a duplicate."""
    MockConfigEntry(
        domain=DOMAIN, title="Cabin", data=USER_INPUT, unique_id="61.35_16.39"
    ).add_to_hass(hass)

    result = await hass.config_entries.options.async_init(config_entry.entry_id)
    result = await hass.config_entries.options.async_configure(
        result["flow_id"],
        {CONF_LATITUDE: 61.35, CONF_LONGITUDE: 16.39, CONF_AREA_M2: 50},
    )

    assert result["type"] is FlowResultType.FORM
    assert result["errors"] == {"base": "already_configured"}
    assert config_entry.unique_id == "59.33_18.07"
    assert mock_api.call_count == 0

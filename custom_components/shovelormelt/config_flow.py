"""Config flow for Shovel or Melt: a location and a driveway size, no YAML."""

from __future__ import annotations

import logging
from typing import Any

from homeassistant.config_entries import (
    ConfigEntry,
    ConfigFlow,
    ConfigFlowResult,
    OptionsFlow,
)
from homeassistant.const import CONF_LATITUDE, CONF_LONGITUDE, CONF_NAME, UnitOfArea
from homeassistant.core import HomeAssistant, callback
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.selector import (
    NumberSelector,
    NumberSelectorConfig,
    NumberSelectorMode,
    TextSelector,
)
import voluptuous as vol

from .api import (
    ShovelOrMeltError,
    ShovelOrMeltInvalidRequest,
    ShovelOrMeltRetryLater,
    async_get_verdict,
)
from .const import CONF_AREA_M2, DEFAULT_AREA_M2, DOMAIN, MAX_AREA_M2, MIN_AREA_M2
from .coordinator import entry_settings

_LOGGER = logging.getLogger(__name__)


def _coordinate(limit: int) -> NumberSelector:
    return NumberSelector(
        NumberSelectorConfig(
            min=-limit, max=limit, step="any", mode=NumberSelectorMode.BOX
        )
    )


LOCATION_SCHEMA = {
    vol.Required(CONF_LATITUDE): _coordinate(90),
    vol.Required(CONF_LONGITUDE): _coordinate(180),
    vol.Required(CONF_AREA_M2): NumberSelector(
        NumberSelectorConfig(
            min=MIN_AREA_M2,
            max=MAX_AREA_M2,
            step=1,
            mode=NumberSelectorMode.BOX,
            unit_of_measurement=UnitOfArea.SQUARE_METERS,
        )
    ),
}


def location_unique_id(latitude: float, longitude: float) -> str:
    """One entry per location, as the API sees it: rounded to 2 decimals (about 1 km)."""
    return f"{latitude:.2f}_{longitude:.2f}"


async def _async_validate(
    hass: HomeAssistant, user_input: dict[str, Any]
) -> dict[str, str]:
    """Ask the API once; return the form errors, empty when it answers with a verdict."""
    try:
        await async_get_verdict(
            async_get_clientsession(hass),
            user_input[CONF_LATITUDE],
            user_input[CONF_LONGITUDE],
            int(user_input[CONF_AREA_M2]),
        )
    except ShovelOrMeltInvalidRequest as err:
        if err.code == "invalid_area":
            return {CONF_AREA_M2: "invalid_area"}
        return {"base": "invalid_location"}
    except ShovelOrMeltRetryLater:
        return {"base": "rate_limited"}
    except ShovelOrMeltError as err:
        _LOGGER.debug("Cannot get a verdict: %s", err)
        return {"base": "cannot_connect"}
    return {}


def _clean(user_input: dict[str, Any]) -> dict[str, Any]:
    """The area as a whole number, as the API rounds it."""
    return {**user_input, CONF_AREA_M2: int(round(user_input[CONF_AREA_M2]))}


class ShovelOrMeltConfigFlow(ConfigFlow, domain=DOMAIN):
    """Add a location."""

    VERSION = 1

    async def async_step_user(
        self, user_input: dict[str, Any] | None = None
    ) -> ConfigFlowResult:
        """Ask for the location, defaulting to Home Assistant's home."""
        errors: dict[str, str] = {}
        if user_input is not None:
            user_input = _clean(user_input)
            await self.async_set_unique_id(
                location_unique_id(
                    user_input[CONF_LATITUDE], user_input[CONF_LONGITUDE]
                )
            )
            self._abort_if_unique_id_configured()
            errors = await _async_validate(self.hass, user_input)
            if not errors:
                name = (
                    user_input.pop(CONF_NAME).strip() or self.hass.config.location_name
                )
                return self.async_create_entry(
                    title=name, data={CONF_NAME: name, **user_input}
                )

        schema = vol.Schema(
            {
                vol.Required(
                    CONF_NAME, default=self.hass.config.location_name
                ): TextSelector(),
                **LOCATION_SCHEMA,
            }
        )
        suggested = user_input or {
            CONF_LATITUDE: self.hass.config.latitude,
            CONF_LONGITUDE: self.hass.config.longitude,
            CONF_AREA_M2: DEFAULT_AREA_M2,
        }
        return self.async_show_form(
            step_id="user",
            data_schema=self.add_suggested_values_to_schema(schema, suggested),
            errors=errors,
        )

    @staticmethod
    @callback
    def async_get_options_flow(config_entry: ConfigEntry) -> OptionsFlow:
        """Change the location or the driveway size later."""
        return ShovelOrMeltOptionsFlow()


class ShovelOrMeltOptionsFlow(OptionsFlow):
    """Change the location or the driveway size."""

    async def async_step_init(
        self, user_input: dict[str, Any] | None = None
    ) -> ConfigFlowResult:
        """Show the current settings; check new ones like a new entry."""
        errors: dict[str, str] = {}
        if user_input is not None:
            user_input = _clean(user_input)
            unique_id = location_unique_id(
                user_input[CONF_LATITUDE], user_input[CONF_LONGITUDE]
            )
            if any(
                entry.unique_id == unique_id
                for entry in self.hass.config_entries.async_entries(DOMAIN)
                if entry.entry_id != self.config_entry.entry_id
            ):
                errors = {"base": "already_configured"}
            else:
                errors = await _async_validate(self.hass, user_input)
            if not errors:
                # Both at once: a separate unique_id update would reload the entry
                # with the old options first.
                self.hass.config_entries.async_update_entry(
                    self.config_entry, unique_id=unique_id, options=user_input
                )
                return self.async_create_entry(data=user_input)

        latitude, longitude, area_m2 = entry_settings(self.config_entry)
        suggested = user_input or {
            CONF_LATITUDE: latitude,
            CONF_LONGITUDE: longitude,
            CONF_AREA_M2: area_m2,
        }
        return self.async_show_form(
            step_id="init",
            data_schema=self.add_suggested_values_to_schema(
                vol.Schema(LOCATION_SCHEMA), suggested
            ),
            errors=errors,
        )

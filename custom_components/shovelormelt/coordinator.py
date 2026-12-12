"""Polls the verdict for one location."""

from __future__ import annotations

from datetime import datetime, timedelta
import logging

from homeassistant.config_entries import ConfigEntry
from homeassistant.const import CONF_LATITUDE, CONF_LONGITUDE
from homeassistant.core import HomeAssistant
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.update_coordinator import DataUpdateCoordinator, UpdateFailed
from homeassistant.util import dt as dt_util

from .api import (
    ShovelOrMeltError,
    ShovelOrMeltInvalidRequest,
    ShovelOrMeltRetryLater,
    Verdict,
    async_get_verdict,
)
from .const import CONF_AREA_M2, DEFAULT_AREA_M2, DOMAIN, UPDATE_INTERVAL

_LOGGER = logging.getLogger(__name__)

type ShovelOrMeltConfigEntry = ConfigEntry[ShovelOrMeltCoordinator]


def entry_settings(entry: ConfigEntry) -> tuple[float, float, int]:
    """Latitude, longitude and driveway area: the options win over the first setup."""
    settings = {**entry.data, **entry.options}
    return (
        settings[CONF_LATITUDE],
        settings[CONF_LONGITUDE],
        int(settings.get(CONF_AREA_M2, DEFAULT_AREA_M2)),
    )


class ShovelOrMeltCoordinator(DataUpdateCoordinator[Verdict]):
    """Fetches the verdict every 30 minutes."""

    config_entry: ShovelOrMeltConfigEntry

    def __init__(self, hass: HomeAssistant, entry: ShovelOrMeltConfigEntry) -> None:
        """Set up the coordinator for a config entry."""
        super().__init__(
            hass,
            _LOGGER,
            config_entry=entry,
            name=f"{DOMAIN} {entry.title}",
            update_interval=UPDATE_INTERVAL,
        )
        self._session = async_get_clientsession(hass)
        # After a 429 (or a 503 with Retry-After), no request before this time.
        self._retry_not_before: datetime | None = None

    async def _async_update_data(self) -> Verdict:
        now = dt_util.utcnow()
        if self._retry_not_before is not None and now < self._retry_not_before:
            raise UpdateFailed(
                f"The API asked to wait until {self._retry_not_before.isoformat()}"
            )
        latitude, longitude, area_m2 = entry_settings(self.config_entry)
        try:
            return await async_get_verdict(self._session, latitude, longitude, area_m2)
        except ShovelOrMeltRetryLater as err:
            self._retry_not_before = now + timedelta(seconds=err.retry_after)
            raise UpdateFailed(
                f"The API asked to wait {err.retry_after} s ({err.code})"
            ) from err
        except ShovelOrMeltInvalidRequest as err:
            raise UpdateFailed(f"The API refused the request: {err.code}") from err
        except ShovelOrMeltError as err:
            raise UpdateFailed(str(err)) from err

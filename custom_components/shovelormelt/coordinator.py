"""Polls the verdict for one location."""

from __future__ import annotations

from datetime import datetime, timedelta
import logging

from homeassistant.config_entries import ConfigEntry
from homeassistant.const import CONF_LATITUDE, CONF_LONGITUDE
from homeassistant.core import HomeAssistant
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.storage import Store
from homeassistant.helpers.update_coordinator import DataUpdateCoordinator, UpdateFailed
from homeassistant.util import dt as dt_util

from .api import (
    ShovelOrMeltError,
    ShovelOrMeltInvalidRequest,
    ShovelOrMeltRetryLater,
    Verdict,
    async_get_verdict,
)
from .const import (
    CONF_AREA_M2,
    DEFAULT_AREA_M2,
    DOMAIN,
    SHOVELED_MAX_AGE,
    STORAGE_VERSION,
    UPDATE_INTERVAL,
)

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
        # When the snow was last cleared, kept per config entry so it survives a restart.
        self._store = Store[dict[str, str | None]](
            hass, STORAGE_VERSION, f"{DOMAIN}.{entry.entry_id}"
        )
        self._shoveled_at: datetime | None = None

    @property
    def shoveled_at(self) -> datetime | None:
        """When the snow was last cleared; None if never, or too long ago for the API."""
        at = self._shoveled_at
        if at is None or at <= dt_util.utcnow() - SHOVELED_MAX_AGE:
            return None
        return at

    async def _async_setup(self) -> None:
        """Read the time the snow was last cleared."""
        stored = await self._store.async_load()
        value = stored.get("shoveled_at") if stored else None
        at = dt_util.parse_datetime(value) if isinstance(value, str) else None
        if at is not None and at.tzinfo is not None:
            self._shoveled_at = min(dt_util.as_utc(at), dt_util.utcnow())

    async def async_set_shoveled(self, at: datetime) -> None:
        """Remember that the snow was cleared at `at` (a future time counts as now), and poll."""
        self._shoveled_at = min(dt_util.as_utc(at), dt_util.utcnow())
        await self._store.async_save({"shoveled_at": self._shoveled_at.isoformat()})
        await self.async_refresh()
        # A failed poll does not tell the entities, and they show the new time.
        self.async_update_listeners()

    async def _async_update_data(self) -> Verdict:
        now = dt_util.utcnow()
        shoveled_at = self.shoveled_at
        if shoveled_at is None and self._shoveled_at is not None:
            # Too old for the API: forget it.
            self._shoveled_at = None
            await self._store.async_save({"shoveled_at": None})
        if self._retry_not_before is not None and now < self._retry_not_before:
            raise UpdateFailed(
                f"The API asked to wait until {self._retry_not_before.isoformat()}"
            )
        latitude, longitude, area_m2 = entry_settings(self.config_entry)
        try:
            return await async_get_verdict(
                self._session, latitude, longitude, area_m2, shoveled_at
            )
        except ShovelOrMeltRetryLater as err:
            self._retry_not_before = now + timedelta(seconds=err.retry_after)
            raise UpdateFailed(
                f"The API asked to wait {err.retry_after} s ({err.code})"
            ) from err
        except ShovelOrMeltInvalidRequest as err:
            raise UpdateFailed(f"The API refused the request: {err.code}") from err
        except ShovelOrMeltError as err:
            raise UpdateFailed(str(err)) from err

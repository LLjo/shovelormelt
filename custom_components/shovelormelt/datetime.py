"""Date time "Last shoveled": when the snow was last cleared."""

from __future__ import annotations

from datetime import datetime

from homeassistant.components.datetime import DateTimeEntity, DateTimeEntityDescription
from homeassistant.core import HomeAssistant
from homeassistant.helpers import config_validation as cv, entity_platform
from homeassistant.helpers.entity_platform import AddEntitiesCallback
from homeassistant.util import dt as dt_util
import voluptuous as vol

from .const import ATTR_TIME, SERVICE_MARK_SHOVELED
from .coordinator import ShovelOrMeltConfigEntry
from .entity import ShovelOrMeltLocalEntity

LAST_SHOVELED = DateTimeEntityDescription(
    key="last_shoveled", translation_key="last_shoveled"
)


async def async_setup_entry(
    hass: HomeAssistant,
    entry: ShovelOrMeltConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    """Add the date time of a location, and the service that sets it."""
    async_add_entities([LastShoveledDateTime(entry.runtime_data, LAST_SHOVELED)])
    entity_platform.async_get_current_platform().async_register_entity_service(
        SERVICE_MARK_SHOVELED,
        {vol.Optional(ATTR_TIME): cv.datetime},
        "async_mark_shoveled",
    )


class LastShoveledDateTime(ShovelOrMeltLocalEntity, DateTimeEntity):
    """When the snow was last cleared; the verdict counts only the snow after it."""

    @property
    def native_value(self) -> datetime | None:
        """The time, unknown if never set or older than the API takes (72 hours)."""
        return self.coordinator.shoveled_at

    async def async_set_value(self, value: datetime) -> None:
        """Set an earlier time ("Earlier..."); a time in the future counts as now."""
        await self.coordinator.async_set_shoveled(value)

    async def async_mark_shoveled(self, time: datetime | None = None) -> None:
        """The service: the snow was cleared at `time`, which is now if left out."""
        await self.coordinator.async_set_shoveled(
            dt_util.utcnow() if time is None else time
        )

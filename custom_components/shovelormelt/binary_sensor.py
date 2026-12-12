"""Binary sensor "Shovel needed": a pass is planned within about 12 hours."""

from __future__ import annotations

from homeassistant.components.binary_sensor import (
    BinarySensorEntity,
    BinarySensorEntityDescription,
)
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback
from homeassistant.util import dt as dt_util

from .const import SHOVEL_NEEDED_WITHIN
from .coordinator import ShovelOrMeltConfigEntry
from .entity import ShovelOrMeltEntity

SHOVEL_NEEDED = BinarySensorEntityDescription(
    key="shovel_needed", translation_key="shovel_needed"
)


async def async_setup_entry(
    hass: HomeAssistant,
    entry: ShovelOrMeltConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    """Add the binary sensor of a location."""
    async_add_entities([ShovelNeededBinarySensor(entry.runtime_data, SHOVEL_NEEDED)])


class ShovelNeededBinarySensor(ShovelOrMeltEntity, BinarySensorEntity):
    """On when the plan has a pass in the next 12 hours (the current hour counts)."""

    @property
    def is_on(self) -> bool:
        """Whether a pass is due within 12 hours, as of the latest poll or state write."""
        limit = dt_util.utcnow() + SHOVEL_NEEDED_WITHIN
        return any(at <= limit for at in self.coordinator.data.passes)

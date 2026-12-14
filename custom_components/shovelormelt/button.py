"""Button "Mark as shoveled": the snow was just cleared."""

from __future__ import annotations

from homeassistant.components.button import ButtonEntity, ButtonEntityDescription
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback
from homeassistant.util import dt as dt_util

from .coordinator import ShovelOrMeltConfigEntry
from .entity import ShovelOrMeltLocalEntity

MARK_SHOVELED = ButtonEntityDescription(
    key="mark_shoveled", translation_key="mark_shoveled"
)


async def async_setup_entry(
    hass: HomeAssistant,
    entry: ShovelOrMeltConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    """Add the button of a location."""
    async_add_entities([MarkShoveledButton(entry.runtime_data, MARK_SHOVELED)])


class MarkShoveledButton(ShovelOrMeltLocalEntity, ButtonEntity):
    """Sets "Last shoveled" to now and asks the API again."""

    async def async_press(self) -> None:
        """The driveway was just shoveled."""
        await self.coordinator.async_set_shoveled(dt_util.utcnow())

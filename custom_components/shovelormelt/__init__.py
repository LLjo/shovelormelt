"""Shovel or Melt: when to shovel your snow, if at all, for the least effort."""

from __future__ import annotations

from homeassistant.const import Platform
from homeassistant.core import HomeAssistant
from homeassistant.helpers.storage import Store

from .const import DOMAIN, STORAGE_VERSION
from .coordinator import ShovelOrMeltConfigEntry, ShovelOrMeltCoordinator

PLATFORMS: list[Platform] = [
    Platform.BINARY_SENSOR,
    Platform.BUTTON,
    Platform.DATETIME,
    Platform.SENSOR,
]


async def async_setup_entry(
    hass: HomeAssistant, entry: ShovelOrMeltConfigEntry
) -> bool:
    """Set up a location from a config entry."""
    coordinator = ShovelOrMeltCoordinator(hass, entry)
    await coordinator.async_config_entry_first_refresh()
    entry.runtime_data = coordinator
    await hass.config_entries.async_forward_entry_setups(entry, PLATFORMS)
    entry.async_on_unload(entry.add_update_listener(_async_reload_entry))
    return True


async def async_unload_entry(
    hass: HomeAssistant, entry: ShovelOrMeltConfigEntry
) -> bool:
    """Unload a config entry."""
    return await hass.config_entries.async_unload_platforms(entry, PLATFORMS)


async def async_remove_entry(
    hass: HomeAssistant, entry: ShovelOrMeltConfigEntry
) -> None:
    """Forget the time the snow was last cleared."""
    await Store(hass, STORAGE_VERSION, f"{DOMAIN}.{entry.entry_id}").async_remove()


async def _async_reload_entry(
    hass: HomeAssistant, entry: ShovelOrMeltConfigEntry
) -> None:
    """Apply changed options."""
    await hass.config_entries.async_reload(entry.entry_id)

"""Base entity: one device per location."""

from __future__ import annotations

from homeassistant.helpers.device_registry import DeviceEntryType, DeviceInfo
from homeassistant.helpers.entity import EntityDescription
from homeassistant.helpers.update_coordinator import CoordinatorEntity

from .const import ATTRIBUTION, DOMAIN
from .coordinator import ShovelOrMeltCoordinator


class ShovelOrMeltEntity(CoordinatorEntity[ShovelOrMeltCoordinator]):
    """An entity of the device "Shovel or Melt <name>"."""

    _attr_attribution = ATTRIBUTION
    _attr_has_entity_name = True

    def __init__(
        self, coordinator: ShovelOrMeltCoordinator, description: EntityDescription
    ) -> None:
        """Attach the entity to its location's device."""
        super().__init__(coordinator)
        self.entity_description = description
        entry = coordinator.config_entry
        self._attr_unique_id = f"{entry.entry_id}_{description.key}"
        self._attr_device_info = DeviceInfo(
            identifiers={(DOMAIN, entry.entry_id)},
            name=f"Shovel or Melt {entry.title}",
            manufacturer="Shovel or Melt",
            entry_type=DeviceEntryType.SERVICE,
            configuration_url="https://shovelormelt.com",
        )


class ShovelOrMeltLocalEntity(ShovelOrMeltEntity):
    """An entity that works on what is kept here, so it needs no answer from the API."""

    @property
    def available(self) -> bool:
        """Always: marking the driveway as shoveled works while the API is down."""
        return True

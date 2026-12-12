"""Sensors: the verdict, the next shovel time, and the numbers behind them."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime
from typing import Any

from homeassistant.components.sensor import (
    SensorDeviceClass,
    SensorEntity,
    SensorEntityDescription,
    SensorStateClass,
)
from homeassistant.const import PERCENTAGE, UnitOfLength, UnitOfPrecipitationDepth
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .api import Verdict
from .const import VERDICTS
from .coordinator import ShovelOrMeltConfigEntry
from .entity import ShovelOrMeltEntity


@dataclass(frozen=True, kw_only=True)
class ShovelOrMeltSensorEntityDescription(SensorEntityDescription):
    """A sensor read from the verdict."""

    value_fn: Callable[[Verdict], str | float | datetime | None]
    attributes_fn: Callable[[Verdict], dict[str, Any]] | None = None


SENSORS: tuple[ShovelOrMeltSensorEntityDescription, ...] = (
    ShovelOrMeltSensorEntityDescription(
        key="verdict",
        translation_key="verdict",
        device_class=SensorDeviceClass.ENUM,
        options=VERDICTS,
        value_fn=lambda v: v.verdict,
        attributes_fn=lambda v: {
            "reason": v.reason,
            "plan": v.plan,
            "melt_by": v.melt_by.isoformat() if v.melt_by else None,
            "confidence": v.confidence,
        },
    ),
    ShovelOrMeltSensorEntityDescription(
        key="next_shovel",
        translation_key="next_shovel",
        device_class=SensorDeviceClass.TIMESTAMP,
        value_fn=lambda v: v.next_shovel,
    ),
    ShovelOrMeltSensorEntityDescription(
        key="current_snow",
        translation_key="current_snow",
        device_class=SensorDeviceClass.DISTANCE,
        native_unit_of_measurement=UnitOfLength.CENTIMETERS,
        state_class=SensorStateClass.MEASUREMENT,
        suggested_display_precision=1,
        value_fn=lambda v: v.current_snow_cm,
    ),
    ShovelOrMeltSensorEntityDescription(
        key="new_snow_next_24h",
        translation_key="new_snow_next_24h",
        device_class=SensorDeviceClass.PRECIPITATION,
        native_unit_of_measurement=UnitOfPrecipitationDepth.CENTIMETERS,
        state_class=SensorStateClass.MEASUREMENT,
        suggested_display_precision=1,
        value_fn=lambda v: v.new_snow_next_24h_cm,
    ),
    ShovelOrMeltSensorEntityDescription(
        key="confidence",
        translation_key="confidence",
        native_unit_of_measurement=PERCENTAGE,
        state_class=SensorStateClass.MEASUREMENT,
        value_fn=lambda v: round(v.confidence * 100),
    ),
)


async def async_setup_entry(
    hass: HomeAssistant,
    entry: ShovelOrMeltConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    """Add the sensors of a location."""
    async_add_entities(
        ShovelOrMeltSensor(entry.runtime_data, description) for description in SENSORS
    )


class ShovelOrMeltSensor(ShovelOrMeltEntity, SensorEntity):
    """A sensor of a location."""

    entity_description: ShovelOrMeltSensorEntityDescription

    @property
    def native_value(self) -> str | float | datetime | None:
        """The value from the latest verdict."""
        return self.entity_description.value_fn(self.coordinator.data)

    @property
    def extra_state_attributes(self) -> dict[str, Any] | None:
        """Extra details from the latest verdict, for the verdict sensor."""
        if self.entity_description.attributes_fn is None:
            return None
        return self.entity_description.attributes_fn(self.coordinator.data)

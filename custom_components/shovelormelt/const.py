"""Constants for Shovel or Melt."""

from datetime import timedelta
from typing import Final

DOMAIN: Final = "shovelormelt"

API_URL: Final = "https://api.shovelormelt.com/v1/verdict"
API_TIMEOUT: Final = 30

ATTRIBUTION: Final = "Weather data by Open-Meteo"

CONF_AREA_M2: Final = "area_m2"
DEFAULT_AREA_M2: Final = 50
MIN_AREA_M2: Final = 5
MAX_AREA_M2: Final = 2000

# The API refreshes its forecast every 30 minutes, so polling more often gains nothing.
UPDATE_INTERVAL: Final = timedelta(minutes=30)

# How far ahead a planned pass turns "Shovel needed" on.
SHOVEL_NEEDED_WITHIN: Final = timedelta(hours=12)

# When a 429 comes without a usable Retry-After.
DEFAULT_RETRY_AFTER: Final = 60
# The longest wait the API asks for is until 00:00 UTC (daily_capacity); a longer one is broken.
MAX_RETRY_AFTER: Final = 24 * 3600

# The API takes `shoveled_at` up to 72 hours back. A time is dropped 5 minutes short of that, so a
# clock that runs a little ahead of ours never makes the API answer 400 `invalid_shoveled_at`.
SHOVELED_MAX_AGE: Final = timedelta(hours=72) - timedelta(minutes=5)

STORAGE_VERSION: Final = 1

SERVICE_MARK_SHOVELED: Final = "mark_shoveled"
ATTR_TIME: Final = "time"

VERDICTS: Final = [
    "no_snow",
    "no_need",
    "skip_it_melts",
    "shovel_now",
    "shovel_later",
    "shovel_twice",
]

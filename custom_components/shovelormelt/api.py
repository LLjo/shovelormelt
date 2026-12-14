"""Client for the Shovel or Melt API (https://api.shovelormelt.com/openapi.json)."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime
from http import HTTPStatus
import math
from typing import Any

import aiohttp
from homeassistant.util import dt as dt_util

from .const import (
    API_TIMEOUT,
    API_URL,
    DEFAULT_RETRY_AFTER,
    MAX_RETRY_AFTER,
    VERDICTS,
)


class ShovelOrMeltError(Exception):
    """The API gave no verdict."""


class ShovelOrMeltConnectionError(ShovelOrMeltError):
    """The API could not be reached, failed, or sent something that is not a verdict."""


class ShovelOrMeltInvalidRequest(ShovelOrMeltError):
    """The API refused the request (400): `code` is its error, such as `invalid_area`."""

    def __init__(self, code: str, message: str) -> None:
        """Keep the API's error code."""
        super().__init__(message)
        self.code = code


class ShovelOrMeltRetryLater(ShovelOrMeltError):
    """Rate limited (429), or no forecast for now (503): ask again in `retry_after` seconds."""

    def __init__(self, code: str, retry_after: int) -> None:
        """Keep how long to wait."""
        super().__init__(f"{code}, retry after {retry_after} s")
        self.code = code
        self.retry_after = retry_after


@dataclass(frozen=True)
class Verdict:
    """The parts of a verdict the entities show."""

    verdict: str
    reason: str
    plan: list[dict[str, Any]]
    # The `at` of each pass in `plan`, parsed.
    passes: list[datetime]
    melt_by: datetime | None
    confidence: float
    current_snow_cm: float
    new_snow_next_24h_cm: float

    @property
    def next_shovel(self) -> datetime | None:
        """When the first pass of the plan is, if there is one."""
        return self.passes[0] if self.passes else None


def _time(value: Any) -> datetime:
    """An RFC 3339 time with a UTC offset, as the API sends them."""
    if not isinstance(value, str) or (at := dt_util.parse_datetime(value)) is None:
        raise ValueError(f"not a time: {value!r}")
    if at.tzinfo is None:
        raise ValueError(f"time without a UTC offset: {value!r}")
    return at


def _number(value: Any) -> float:
    """A finite number (JSON has no NaN or infinity, but a broken body might)."""
    if isinstance(value, bool) or not isinstance(value, int | float):
        raise ValueError(f"not a number: {value!r}")
    if not math.isfinite(value):
        raise ValueError(f"not a finite number: {value!r}")
    return float(value)


def parse_verdict(body: Any) -> Verdict:
    """Read a /v1/verdict body; raise ShovelOrMeltConnectionError if it is not one."""
    try:
        verdict = body["verdict"]
        if verdict not in VERDICTS:
            raise ValueError(f"unknown verdict {verdict!r}")
        plan = body["plan"]
        if not isinstance(plan, list):
            raise ValueError("plan is not a list")
        reason = body["reason"]
        if not isinstance(reason, str):
            raise ValueError(f"reason is not text: {reason!r}")
        melt_by = body["melt_by"]
        return Verdict(
            verdict=verdict,
            reason=reason,
            plan=plan,
            passes=[_time(p["at"]) for p in plan],
            melt_by=None if melt_by is None else _time(melt_by),
            confidence=_number(body["confidence"]),
            current_snow_cm=_number(body["current_snow_cm"]),
            new_snow_next_24h_cm=_number(body["new_snow_next_24h_cm"]),
        )
    except (KeyError, TypeError, ValueError) as err:
        raise ShovelOrMeltConnectionError(f"Not a verdict: {err}") from err


def _retry_after(response: aiohttp.ClientResponse) -> int:
    """Seconds to wait, from Retry-After: at least 1, at most a day."""
    try:
        seconds = int(response.headers["Retry-After"])
    except (KeyError, ValueError):
        return DEFAULT_RETRY_AFTER
    return min(max(seconds, 1), MAX_RETRY_AFTER)


async def async_get_verdict(
    session: aiohttp.ClientSession,
    latitude: float,
    longitude: float,
    area_m2: int,
    shoveled_at: datetime | None = None,
) -> Verdict:
    """Ask the API for the verdict at a location, for a driveway of `area_m2`.

    With `shoveled_at` (within the last 72 hours), only the snow after it counts.
    """
    params = {
        # The API rounds to 2 decimals (about 1 km) anyway.
        "lat": f"{latitude:.2f}",
        "lon": f"{longitude:.2f}",
        "area_m2": str(round(area_m2)),
    }
    if shoveled_at is not None:
        params["shoveled_at"] = dt_util.as_utc(shoveled_at).strftime(
            "%Y-%m-%dT%H:%M:%SZ"
        )
    try:
        async with session.get(
            API_URL, params=params, timeout=aiohttp.ClientTimeout(total=API_TIMEOUT)
        ) as response:
            try:
                body = await response.json(content_type=None)
            except ValueError:
                body = None
            code = body.get("error", "") if isinstance(body, dict) else ""
            if response.status == HTTPStatus.TOO_MANY_REQUESTS or (
                response.status == HTTPStatus.SERVICE_UNAVAILABLE
                and "Retry-After" in response.headers
            ):
                raise ShovelOrMeltRetryLater(
                    code or str(response.status), _retry_after(response)
                )
            if response.status == HTTPStatus.BAD_REQUEST:
                raise ShovelOrMeltInvalidRequest(
                    code, body.get("message", "") if isinstance(body, dict) else ""
                )
            if response.status != HTTPStatus.OK:
                raise ShovelOrMeltConnectionError(
                    f"HTTP {response.status} {code}".strip()
                )
    except (aiohttp.ClientError, TimeoutError) as err:
        raise ShovelOrMeltConnectionError(
            f"Cannot reach the Shovel or Melt API: {err}"
        ) from err
    return parse_verdict(body)

"""Client for the Shovel or Melt API (https://api.shovelormelt.com/openapi.json)."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime
from http import HTTPStatus
from typing import Any

import aiohttp
from homeassistant.util import dt as dt_util

from .const import API_TIMEOUT, API_URL, DEFAULT_RETRY_AFTER, VERDICTS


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
    melt_by: datetime | None
    confidence: float
    current_snow_cm: float
    new_snow_next_24h_cm: float

    @property
    def passes(self) -> list[datetime]:
        """The times of every pass in the plan, in order."""
        # parse_verdict checked that every time parses.
        return [dt_util.parse_datetime(p["at"]) for p in self.plan]  # type: ignore[misc]

    @property
    def next_shovel(self) -> datetime | None:
        """When the first pass of the plan is, if there is one."""
        return self.passes[0] if self.plan else None


def parse_verdict(body: Any) -> Verdict:
    """Read a /v1/verdict body; raise ShovelOrMeltConnectionError if it is not one."""
    try:
        verdict = body["verdict"]
        if verdict not in VERDICTS:
            raise ValueError(f"unknown verdict {verdict!r}")
        plan = body["plan"]
        if not isinstance(plan, list) or any(
            dt_util.parse_datetime(p["at"]) is None for p in plan
        ):
            raise ValueError("plan without times")
        melt_by = body["melt_by"]
        return Verdict(
            verdict=verdict,
            reason=str(body["reason"]),
            plan=plan,
            melt_by=dt_util.parse_datetime(melt_by) if melt_by else None,
            confidence=float(body["confidence"]),
            current_snow_cm=float(body["current_snow_cm"]),
            new_snow_next_24h_cm=float(body["new_snow_next_24h_cm"]),
        )
    except (KeyError, TypeError, ValueError) as err:
        raise ShovelOrMeltConnectionError(f"Not a verdict: {err}") from err


def _retry_after(response: aiohttp.ClientResponse) -> int:
    try:
        return max(int(response.headers["Retry-After"]), 1)
    except (KeyError, ValueError):
        return DEFAULT_RETRY_AFTER


async def async_get_verdict(
    session: aiohttp.ClientSession, latitude: float, longitude: float, area_m2: int
) -> Verdict:
    """Ask the API for the verdict at a location, for a driveway of `area_m2`."""
    params = {
        # The API rounds to 2 decimals (about 1 km) anyway.
        "lat": f"{latitude:.2f}",
        "lon": f"{longitude:.2f}",
        "area_m2": str(round(area_m2)),
    }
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

"""Tests for reading a verdict body."""

from __future__ import annotations

from datetime import UTC, datetime
from typing import Any

import pytest

from custom_components.shovelormelt.api import (
    ShovelOrMeltConnectionError,
    parse_verdict,
)


def test_parses_the_fixture(verdict: dict[str, Any]) -> None:
    """The passes are read as aware times."""
    parsed = parse_verdict(verdict)

    assert parsed.next_shovel == datetime(2026, 12, 10, 21, tzinfo=UTC)
    assert len(parsed.passes) == 2
    assert parsed.confidence == 0.97


@pytest.mark.parametrize(
    "change",
    [
        # aiohttp reads JSON with json.loads, which accepts NaN and Infinity.
        {"confidence": float("nan")},
        {"current_snow_cm": float("inf")},
        {"confidence": True},
        {"melt_by": "garbage"},
        {"melt_by": "2026-12-11T13:00:00"},
        {"reason": None},
        {"plan": [{"at": "2026-12-10T22:00:00"}]},
    ],
)
def test_refuses_what_is_not_a_verdict(
    verdict: dict[str, Any], change: dict[str, Any]
) -> None:
    """Values the entities could not show are refused, not passed on."""
    with pytest.raises(ShovelOrMeltConnectionError):
        parse_verdict({**verdict, **change})

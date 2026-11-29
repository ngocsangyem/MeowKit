"""
The Python scrubber against the shared key-shapes fixture
(`.claude/hooks/__tests__/fixtures/key-shapes.json`). `mask.py` records what it does today,
so a pattern change shows up as a fixture diff beside the JS scrubber's column.
"""

import json
import os
import sys

import pytest

_SKILL_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if _SKILL_DIR not in sys.path:
    sys.path.insert(0, _SKILL_DIR)

from scripts.secret_scrub import scrub_content  # noqa: E402

_FIXTURE = os.path.join(_SKILL_DIR, "..", "..", "hooks", "__tests__", "fixtures", "key-shapes.json")
if not os.path.exists(_FIXTURE):
    pytest.skip("shared fixture lives in the kit repository only", allow_module_level=True)

with open(_FIXTURE, encoding="utf-8") as fh:
    _SHAPES = json.load(fh)["shapes"]


def _sample(parts):
    return "".join(p if isinstance(p, str) else p["r"] * p["n"] for p in parts)


def _secret(parts):
    run = next((p for p in parts if not isinstance(p, str)), None)
    return run["r"] * run["n"] if run else _sample(parts)


@pytest.mark.parametrize("shape", _SHAPES, ids=[s["id"] for s in _SHAPES])
def test_python_scrubber_matches_fixture(shape):
    out = scrub_content(f"before {_sample(shape['parts'])} after")
    assert (_secret(shape["parts"]) not in out) == shape["mask"]["py"]

#!/usr/bin/env python3
"""Sprint capacity bin-packing for mk:planning-engine.

Usage:
    echo '<json>' | python3 capacity-bin.py

Input (JSON on stdin):
    {
        "tickets": [
            {"key": "PROJ-1", "points": 5, "summary": "OAuth login"},
            {"key": "PROJ-2", "points": 8, "summary": "Session refresh"},
            {"key": "PROJ-3", "points": null, "summary": "Unestimated ticket"}
        ],
        "capacity": 40
    }

Output (JSON on stdout):
    {
        "capacity": 40,
        "fits": [{"key": "PROJ-1", "points": 5}, ...],
        "overflow": [...],
        "unestimated": [{"key": "PROJ-3", "summary": "..."}],
        "total_estimated_points": 13,
        "estimated_count": 2,
        "total_count": 3,
        "incomplete": true,
        "remaining_capacity": 27
    }
"""

import json
import math
import sys


def validate_input(data: object) -> None:
    if not isinstance(data, dict):
        raise ValueError("input must be an object")
    tickets = data.get("tickets", [])
    if not isinstance(tickets, list):
        raise ValueError("tickets must be an array")

    def valid_number(value: object) -> bool:
        return (isinstance(value, (int, float)) and not isinstance(value, bool)
                and (not isinstance(value, float) or math.isfinite(value)) and value >= 0)

    if not valid_number(data.get("capacity", 0)):
        raise ValueError("capacity must be a non-negative finite number")
    for index, ticket in enumerate(tickets):
        if not isinstance(ticket, dict):
            raise ValueError(f"tickets[{index}] must be an object")
        if not isinstance(ticket.get("key"), str) or not ticket["key"].strip():
            raise ValueError(f"tickets[{index}].key must be a non-empty string")
        points = ticket.get("points")
        if points is not None and not valid_number(points):
            raise ValueError(f"tickets[{index}].points must be null or a non-negative finite number")


def bin_pack(data: dict) -> dict:
    validate_input(data)
    tickets = data.get("tickets", [])
    capacity = data.get("capacity", 0)

    estimated = []
    unestimated = []

    for t in tickets:
        points = t.get("points")
        if points is None or points == 0:
            unestimated.append({
                "key": t["key"],
                "summary": t.get("summary", ""),
            })
        else:
            estimated.append({
                "key": t["key"],
                "points": points,
                "summary": t.get("summary", ""),
            })

    # Sort by points descending (largest first bin-packing)
    estimated.sort(key=lambda x: x["points"], reverse=True)

    fits = []
    overflow = []
    running_total = 0

    for t in estimated:
        if running_total + t["points"] <= capacity:
            fits.append(t)
            running_total += t["points"]
        else:
            overflow.append(t)

    total_estimated = sum(t["points"] for t in estimated)
    incomplete = len(unestimated) / max(len(tickets), 1) > 0.3

    return {
        "capacity": capacity,
        "fits": fits,
        "overflow": overflow,
        "unestimated": unestimated,
        "total_estimated_points": total_estimated,
        "estimated_count": len(estimated),
        "total_count": len(tickets),
        "incomplete": incomplete,
        "remaining_capacity": capacity - running_total,
    }


if __name__ == "__main__":
    try:
        data = json.load(sys.stdin)
        result = bin_pack(data)
        print(json.dumps(result, indent=2))
    except json.JSONDecodeError as e:
        print(json.dumps({"error": f"Invalid JSON: {e}"}))
        sys.exit(1)
    except ValueError as e:
        print(json.dumps({"error": str(e)}))
        sys.exit(1)

"""Parse a bounded job's numeric Renode export."""
from collections import defaultdict

def parse_trace(trace):
    with trace.open(encoding="utf-8-sig") as stream:
        return parse_lines(stream)


def parse_lines(stream):
    rows = defaultdict(list)
    for line in stream:
        tag, *values = line.split()
        if tag in ("enter", "return", "interrupt", "line"):
            event = (tag, *map(int, values))
            rows["timeline"].append(event)
            if tag in ("enter", "return"):
                rows["callbacks"].append(event)
        else:
            rows[tag].append(tuple(map(int, values)))
    return rows

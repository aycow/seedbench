"""Bounded, deterministic state reconstruction from emulator observations only."""
from collections import Counter, defaultdict
from bisect import bisect_left
from math import isfinite, sqrt
from random import Random
from statistics import fmean

DEFAULTS = {"quick": (256, 6), "standard": (2400, 12), "detailed": (10000, 28),
            "custom": (1000, 12)}
SEED = 300517
LIMIT = 30000


def signature(row):
    return tuple(row.get(k, 0) for k in
                 ("instructions", "blocks", "path", "interrupts", "flags", "loads", "stores", "fp"))


def periodic(sequence):
    """Shortest exact repeating word allowing a final incomplete cycle."""
    n = len(sequence)
    if n < 2:
        return None
    pi = [0] * n
    for i in range(1, n):
        j = pi[i-1]
        while j and sequence[i] != sequence[j]:
            j = pi[j-1]
        pi[i] = j + (sequence[i] == sequence[j])
    p = n - pi[-1]
    return p if 1 < p <= n // 2 else None


def group(rows, limit):
    if type(limit) is not int or not 1 <= len(rows) <= LIMIT or not 1 <= limit <= 64:
        raise ValueError("No complete observation or invalid analysis limit.")
    buckets = defaultdict(list)
    for i, r in enumerate(rows):
        if (r["index"] != i or not 0 < r["instructions"] < 2**32 or
                not 0 < r["blocks"] <= r["instructions"] or
                any(type(x) is not int or x < 0 for x in signature(r))):
            raise ValueError("Partial, corrupt or out-of-order callback signature.")
        buckets[signature(r)].append(i)
    # Avoid merging disjoint cost bands. Reserve room for a second observation
    # in heterogeneous groups by limiting the initial partition size.
    keys = sorted(buckets)
    if len(keys) <= limit:
        chunks = [[k] for k in keys]
    else:
        n = max(1, (limit * 2 + 2) // 3)
        masses = [0]
        for k in keys:
            masses.append(masses[-1] + len(buckets[k]))
        def split(lo, hi):
            if hi-lo < 2:
                return None
            span = keys[hi-1][0] - keys[lo][0]
            total = masses[hi] - masses[lo]
            def score(i):
                a, b = keys[i-1], keys[i]
                gap = ((b[0]-a[0]) + .15*abs(b[1]-a[1]) +
                       sum(abs(u-v) for u, v in zip(a[5:], b[5:])) +
                       (a[3:] != b[3:]) + (a[2] != b[2])*.01)
                balance = min(masses[i]-masses[lo], masses[hi]-masses[i])/total
                return gap + max(1, span)*balance*.18
            idx = max(range(lo+1, hi), key=score)
            return score(idx)*total**.25, idx, lo, hi
        # The highest-cost candidate only represents its exact path mass.
        if limit < 2:
            raise ValueError('Multiple paths need at least two detailed samples.')
        spans = [(0, len(keys)-1), (len(keys)-1, len(keys))]
        candidates = [split(*spans[0])]
        while len(spans) < n:
            best = max(candidates)
            candidates.remove(best)
            _, i, lo, hi = best
            spans.remove((lo, hi))
            for piece in [(lo, i), (i, hi)]:
                spans.append(piece)
                s = split(*piece)
                if s:
                    candidates.append(s)
        chunks = [keys[lo:hi] for lo, hi in sorted(spans)]
    ids = [0]*len(rows)
    members = []
    for state, chunk in enumerate(chunks):
        m = [i for k in chunk for i in buckets[k]]
        members.append(m)
        for i in m:
            ids[i] = state
    return ids, members, len(keys)


def plan(rows, limit=12, seed=SEED):
    if type(seed) is not int or not 0 <= seed < 2**32:
        raise ValueError("Invalid deterministic seed.")
    ids, members, diversity = group(rows, limit)
    n = len(rows)
    period = periodic(ids)
    half = n//2
    left, right = Counter(ids[:half]), Counter(ids[half:2*half])
    shift = sum(abs(left[k]-right[k]) for k in set(ids))/max(1, 2*half)
    # Allocate the observation budget before drawing within each state.
    counts = [1]*len(members)
    while sum(counts) < min(n, limit):
        def priority(i):
            m = members[i]
            if counts[i] == len(m):
                return -1
            lo, hi = rows[m[0]]["instructions"], rows[m[-1]]["instructions"]
            return sqrt(len(m)) * (1 + 12*(hi-lo)/lo) / (counts[i]+1)
        counts[max(range(len(members)), key=priority)] += 1
    random = Random(seed)
    chosen = {}
    groups = []
    for sid, (m, count) in enumerate(zip(members, counts)):
        for j in range(count):
            lo, hi = j*len(m)//count, (j+1)*len(m)//count
            section = m[lo:hi]
            idx = section[random.randrange(len(section))]
            chosen[idx] = len(section)
            groups.append((idx, section))
    return dict(ids=ids, selected=sorted(chosen), weights=chosen, strata=groups,
                distinct=diversity, period=period, shift=shift,
                nonstationary=bool(shift > .22 and not period), seed=seed)


def quantiles(values):
    if not values or any(not isfinite(v) or v <= 0 for v in values):
        raise ValueError("Invalid reconstructed cycle costs.")
    a = sorted(values)
    def quant(p):
        x = (len(a)-1)*p/100
        i = int(x)
        return a[i]+(x-i)*(a[min(i+1, len(a)-1)]-a[i])
    return dict(mean=fmean(a), p50=quant(50), p90=quant(90), p95=quant(95),
                p99=quant(99), max=a[-1], minimum=a[0])


def reconstruct(selection, costs):
    if set(costs) != set(selection["selected"]):
        raise ValueError("Detailed samples do not match the selected callbacks.")
    values = [0]*len(selection["ids"])
    for i, section in selection["strata"]:
        for j in section:
            values[j] = costs[i]
    return values, quantiles(values)


def classify(peak, period, *, sufficient=True, drift=False):
    if not sufficient or not isfinite(period) or not 0 < period or not isfinite(peak) or not peak > 0:
        return "Insufficient evidence"
    ratio = peak / period
    if ratio >= 1:
        return "Likely overload"
    if drift or ratio >= .85:
        return "Near deadline"
    if ratio >= .6:
        return "Elevated demand"
    return "Comfortable"

"""Optional host-side measurements for synthetic audio, independent of the device backend."""
from array import array
import math

class Timing:
    """Fixed storage in 10 us bins up to 2 s. Max and mean remain exact."""
    def __init__(self):
        self.bins = array("I", [0])*200001
        self.n = self.total = self.maximum = 0

    def add(self, ns):
        self.n += 1
        self.total += ns
        self.maximum = max(ns, self.maximum)
        self.bins[min(len(self.bins)-1, (ns+9999)//10000)] += 1

    def report(self):
        if not self.n:
            return None
        result = dict(samples=self.n, max=self.maximum/1e6, mean=self.total/self.n/1e6)
        count = 0
        for i, n in enumerate(self.bins):
            count += n
            for p in (50, 95, 99):
                if count*100 >= p*self.n:
                    result.setdefault("p"+str(p), i/100)
            if "p99" in result:
                break
        return result


def correlate(template, raw):
    """Find the impulse response from both channels, without using an expected lag."""
    y = memoryview(raw).cast("h")
    peak = max(range(len(y)), key=lambda i: abs(y[i]))
    ref = max(range(len(template)), key=lambda i: abs(template[i]))
    if abs(y[peak]) < abs(template[ref])*.8:
        return None
    center = peak//2-ref//2
    best = (0, 0)
    energy = sum(v*v for v in template)
    for offset in range(max(0, center-8), min((len(y)-len(template))//2, center+8)+1):
        chunk = y[2*offset:2*offset+len(template)]
        dot = sum(a*b for a, b in zip(template, chunk))
        norm = math.sqrt(energy*sum(v*v for v in chunk))
        if norm:
            best = max(best, (dot/norm, offset))
    return best if best[0] > .98 else None

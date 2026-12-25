"""Compare idle waits on this host without audio or firmware."""
import json
import threading
import time

from statistics import median

from run import OUT


def measure(wait, samples=300):
    elapsed = []
    for _ in range(samples):
        start = time.perf_counter_ns()
        wait(.0003)
        elapsed.append((time.perf_counter_ns()-start)/1e6)
    elapsed.sort()
    return dict(request_ms=.3, samples=samples, p50=median(elapsed), p95=elapsed[284],
                p99=elapsed[296], max=elapsed[-1])


if __name__ == "__main__":
    results = dict(event=measure(threading.Event().wait), sleep=measure(time.sleep))
    print(results)
    OUT.mkdir(exist_ok=True)
    (OUT/"wakeup.json").write_text(json.dumps(results, indent=2)+"\n")

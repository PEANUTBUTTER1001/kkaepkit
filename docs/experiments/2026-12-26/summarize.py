"""Summarize R1 interval reports without treating them as individual frames."""
import csv
from math import ceil
from pathlib import Path
from statistics import median
import sys


def summarize(path):
    with path.open(encoding="utf-8-sig", newline="") as source:
        rows = list(csv.DictReader(source))
    times = [float(row["elapsed_s"]) for row in rows]
    if any(a >= b for a, b in zip(times, times[1:])):
        raise ValueError("samples out of order")
    # Sample at the end of each 5 s interval. Exclude warm-up and a possible tail.
    samples = [r for r, t in zip(rows, times) if 600.5 < t <= 7801]
    online = [r for r in samples if r["connected"] == "1" and r["ready"] == "2" and r["fps"]]
    print(path.name, "elapsed", times[-1], "largest gap", round(max(b-a for a,b in zip(times,times[1:])), 2))
    print("samples", len(samples), "both ready with report", len(online))
    print("disconnected", sum(r["connected"] != "1" for r in samples),
          "no report", sum(not r["fps"] for r in samples))
    print("metric min median p95 max")
    for field in ("median_us", "p95_us", "fps", "kbps", "cpu_pct", "engine_bytes", "temp_deci_c", "android_pss_kb"):
        pool = online if field in ("median_us", "p95_us", "fps", "kbps") else samples
        values = sorted(float(r[field]) for r in pool if r[field])
        if values:
            print(field, values[0], median(values), values[ceil(.95*len(values))-1], values[-1])
    print("interval p95 over 150 ms", sum(int(r["p95_us"]) > 150000 for r in online))
    print("aggregate fps below 30", sum(int(r["fps"]) < 30 for r in online))
    for start in range(4200, 7800, 600):
        group = [r for r in online if start+.5 < float(r["elapsed_s"]) <= start+600.5]
        def middle(key):
            values = [int(r[key]) for r in group if r[key]]
            return median(values) if values else None
        print("minute", (start-600)//60, "samples", len(group),
              "engine bytes", middle("engine_bytes"), "phone KiB", middle("android_pss_kb"))


if __name__ == "__main__":
    for filename in sys.argv[1:]:
        summarize(Path(filename))

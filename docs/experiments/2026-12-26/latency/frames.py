"""Join optional KkaepKit frame traces on the PC conversion timestamp (microseconds)."""
import argparse
import csv
from math import ceil
from pathlib import Path
from statistics import median

STAGES = ("capture", "compose", "encode", "transfer", "decode", "display", "total")


def records(path, size):
    with path.open(encoding="utf-8-sig") as source:
        for row in csv.reader(source):
            if not row or row[0].startswith("---------"):
                continue
            if len(row) != size:
                raise ValueError(f"Malformed trace in {path.name}")
            yield tuple(map(int, row))


def percentile(values):
    return sorted(values)[ceil(len(values) * .95) - 1] if values else None


def summarize(frames, phone, start, seconds):
    """Count displayed distinct source timestamps, not repeated composition ticks."""
    if seconds < 1:
        raise ValueError("expected positive duration")
    bins = [[0, 0, 0, 0, []] for _ in range(seconds)]
    last = [0, 0]
    stages = [[] for _ in STAGES]
    previous = None
    for converted, _, source, begin, a, b, _, _ in frames:
        if previous is not None and converted <= previous:
            raise ValueError("PC trace duplicated or unordered")
        previous = converted
        second = (converted - start) // 1_000_000
        if second >= seconds:
            break
        if second >= 0:
            bins[second][0] += 1
        if converted not in phone:
            continue
        sent, received, decoded, rendered, offset = phone[converted]
        values = (begin-source, converted-begin, sent-converted,
                  received-sent-offset, decoded-received, rendered-decoded,
                  rendered-source-offset)
        if second >= 0:
            bins[second][1] += 1
            bins[second][4].append(values[-1])
            for column, value in zip(stages, values):
                column.append(value)
        for i, stamp in enumerate((a, b)):
            if stamp > last[i]:
                if second >= 0:
                    bins[second][2+i] += 1
                last[i] = stamp
    if previous is None or previous < start + seconds * 1_000_000:
        raise ValueError("PC trace does not cover requested end")
    return bins, stages


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phone", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("pc", nargs="+", type=Path)
    parser.add_argument("--warmup", type=int, default=600)
    parser.add_argument("--seconds", type=int, default=7200)
    args = parser.parse_args()
    phone = {}
    for stamp, *values in records(args.phone, 6):
        if stamp in phone:
            raise ValueError("duplicate phone timestamp")
        phone[stamp] = values
    start = next(records(args.pc[0], 8))[0] + args.warmup * 1_000_000
    frames = (r for path in args.pc for r in records(path, 8))
    bins, stages = summarize(frames, phone, start, args.seconds)
    with args.output.open("w", newline="", encoding="utf8") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(("second", "submitted", "matched", "a_new", "b_new",
                         "p95_us", "max_us", "above_150ms"))
        for i, (pc, shown, a, b, values) in enumerate(bins):
            writer.writerow((i, pc, shown, a, b, percentile(values),
                             max(values, default=None), sum(x > 150000 for x in values)))
    for name, counts in zip(("submitted", "matched", "A", "B"), zip(*bins)):
        print(name, sum(counts), "fps", round(sum(counts)/args.seconds, 4),
              "median", median(counts), "zero seconds", counts.count(0))
    print("stage_us median p95 max")
    for name, values in zip(STAGES, stages):
        if values:
            print(name, median(values), percentile(values), max(values))
    print("above 150 ms", sum(x > 150000 for x in stages[-1]))


if __name__ == "__main__":
    main()

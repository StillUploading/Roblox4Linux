#!/usr/bin/env python3
"""Analyse un CSV MangoHud (fps, frametime, cpu_load, gpu_load, ram, vram).

Usage: bench_parse.py <fichier.csv>
Sort: avg FPS, 1% low, 0.1% low, p99 frametime (ms), CPU%, GPU%, RAM, VRAM.
"""
import csv
import sys


def parse(path):
    rows = []
    with open(path, newline="", errors="replace") as f:
        r = csv.reader(f)
        header = next(r, None)
        if not header:
            return []
        cols = {name.strip().lower(): i for i, name in enumerate(header)}
        for row in r:
            rows.append((cols, row))
    return rows


def num(row, cols, *names):
    for n in names:
        i = cols.get(n)
        if i is not None and i < len(row):
            try:
                return float(row[i].replace(",", "."))
            except ValueError:
                pass
    return None


def pct(values, p):
    if not values:
        return None
    s = sorted(values)
    k = max(0, min(len(s) - 1, int(round((len(s) - 1) * (1 - p / 100.0)))))
    return s[k]


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    rows = parse(sys.argv[1])
    fps, ft, cpu, gpu, ram, vram = [], [], [], [], [], []
    for cols, row in rows:
        v = num(row, cols, "fps")
        if v is not None and v > 0:
            fps.append(v)
        v = num(row, cols, "frametime")
        if v is not None:
            ft.append(v)
        for lst, names in ((cpu, ("cpu_load", "cpu_load%")), (gpu, ("gpu_load", "gpu_load%")),
                           (ram, ("ram",)), (vram, ("vram",))):
            v = num(row, cols, *names)
            if v is not None:
                lst.append(v)

    def avg(x):
        return sum(x) / len(x) if x else None

    def fmt(v, unit=""):
        return "-" if v is None else f"{v:.1f}{unit}"

    # 1% low : FPS moyen sur le 1% des trames les plus lentes
    one_low = pct(fps, 1)
    low01 = pct(fps, 0.1)
    print(f"échantillons      : {len(rows)}")
    print(f"FPS moyen         : {fmt(avg(fps))}")
    print(f"1% low (approx.)  : {fmt(one_low)}")
    print(f"0.1% low (approx.): {fmt(low01)}")
    print(f"frametime p99 (ms): {fmt(pct(ft, 1))}")
    print(f"CPU moyen (%)     : {fmt(avg(cpu))}")
    print(f"GPU moyen (%)     : {fmt(avg(gpu))}")
    print(f"RAM moyenne (Mo)  : {fmt(avg(ram))}")
    print(f"VRAM moyenne (Mo) : {fmt(avg(vram))}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

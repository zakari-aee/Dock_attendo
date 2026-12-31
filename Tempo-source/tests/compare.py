#!/usr/bin/env python3
"""Compare the CLI to the supplied 42 calculation, without accessing any real seat."""
import json
import os
import random
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timedelta
from pathlib import Path

def fmt(seconds):
    h, m = divmod(round(seconds / 60), 60)
    return f"{h}h {m:02d}m"

def expected(rows, intra, a, b, now):
    locked = sum(max(0, min(now if e is None else e, b) - max(s, a)) for s, e in rows)
    return fmt(intra), fmt(locked), fmt(max(0, intra - locked))

def main():
    rng = random.Random(42)
    app = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/tempo-dock").resolve()
    count = 0
    with tempfile.TemporaryDirectory() as base:
        seat = Path(base, "seat0.json")
        for tz in ("Africa/Casablanca", "Etc/UTC", "America/New_York", "Pacific/Auckland"):
            os.environ["TZ"] = tz
            time.tzset()
            day = datetime.now().replace(hour=0, minute=0, second=0, microsecond=0)
            a, b = day.timestamp(), (day + timedelta(days=1)).timestamp()
            rows = [[], [[a, a+30]], [[a+1, a+91]], [[a-300, a+900], [b-120, b+90]],
                    [[a-400, a-11]], [[a+2, a+2522.747855]], [[time.time()-700, None]]]
            for _ in range(18):
                starts = [rng.uniform(a - 3600, b + 3600) for _ in range(rng.randrange(1, 16))]
                rows.append([[s, s+rng.uniform(0, 4600)] for s in starts])
            for i, intervals in enumerate(rows):
                minutes = rng.randrange(24*60)
                value = f"{minutes//60:02}:{minutes%60:02}"
                original = json.dumps(dict(username="demo", intervals=intervals))
                seat.write_text(original)
                start = time.time()
                out = subprocess.check_output([str(app), "--state", str(seat), "--status", "--intra", value],
                     env=dict(os.environ, APPIMAGE_EXTRACT_AND_RUN="1"), text=True, timeout=5)
                end = time.time()
                fields = dict(line.split(": ", 1) for line in out.splitlines() if ": " in line)
                got = tuple(fields[k].strip() for k in ("Intra time", "Locked time", "Working time"))
                assert got in [expected(intervals, minutes*60, a, b, t) for t in (start, end)], (i, tz, out)
                assert seat.read_text() == original
                count += 1
        for bad in ("not JSON", '{"intervals":[[2]]}'):
            seat.write_text(bad)
            out = subprocess.check_output([str(app), "--state", str(seat), "--intra", "08:00", "--status"],
                    env=dict(os.environ, APPIMAGE_EXTRACT_AND_RUN="1"), text=True)
            assert "unavailable" in out
    print(f"{count} calculations matched in four time zones. Malformed input handled. Fixtures unchanged.")

if __name__ == "__main__":
    main()

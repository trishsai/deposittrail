#!/usr/bin/env python3
"""Measure the desktop app on a Mac. See docs/PERFORMANCE.md for the method and its limits.

    python3 scripts/perf/run.py build                 # release app with the measuring hook
    python3 scripts/perf/run.py measure --work DIR    # all measurements, written to DIR/results.json

Needs `cargo` on PATH. It opens the app's window over and over; leave the Mac alone while it runs.
"""

import argparse
import json
import os
import signal
import shutil
import statistics
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
APP = TARGET / "release" / "deposittrail"
BUSY_LOAD = 8.0


def build():
    env = dict(os.environ)
    # Its own identifier, so it neither meets an installed copy nor touches its window settings.
    subprocess.run(
        ["npx", "tauri", "build", "--no-bundle", "--features", "perf",
         "--config", '{"identifier":"app.deposittrail.perf"}'],
        cwd=ROOT / "app", env=env, check=True,
    )
    for tool in ("dt-bridge", "dt-cli"):
        subprocess.run(["cargo", "build", "--release", "-p", tool], cwd=ROOT, env=env, check=True)


def processes():
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss=,comm="], capture_output=True, text=True).stdout
    found = {}
    for line in out.splitlines():
        pid, ppid, rss, comm = line.split(None, 3)
        found[int(pid)] = (int(ppid), int(rss) * 1024, comm)
    return found


def tree(root, before):
    """The app, its children, and the WebKit helpers that appeared since it was started.

    WebKit's page, network and drawing processes are started by the system, not by the app, so
    they can only be told apart by being new. Another app opening a web view meanwhile would be
    counted too."""
    now = processes()
    mine = {root} if root in now else set()
    grown = True
    while grown:
        grown = False
        for pid, (ppid, _, _) in now.items():
            if ppid in mine and pid not in mine:
                mine.add(pid)
                grown = True
    mine |= {p for p, (_, _, comm) in now.items() if "com.apple.WebKit." in comm and p not in before}
    return mine, now


def footprint(pids):
    """Physical footprint as Activity Monitor counts it, which does not count shared memory twice."""
    total = 0.0
    units = {"KB": 1 / 1024, "MB": 1.0, "GB": 1024.0}
    for pid in pids:
        out = subprocess.run(["footprint", "-p", str(pid)], capture_output=True, text=True).stdout
        for line in out.splitlines():
            if "Footprint:" in line:
                number, unit = line.split("Footprint:")[1].split()[:2]
                total += float(number) * units[unit]
                break
    return round(total, 1)


def memory(root, before):
    mine, now = tree(root, before)
    return {
        "processes": len(mine),
        "resident_mb": round(sum(now[p][1] for p in mine) / 1048576, 1),
        "footprint_mb": footprint(mine),
        "each_mb": {f"{now[p][2].rsplit('/', 1)[-1]} {p}": round(now[p][1] / 1048576, 1) for p in mine},
    }


def launch(work, data, phase, extra=None, after=0.0, limit=900):
    """One start of the app. Returns what the page reported, with memory seen along the way."""
    out = work / "report.jsonl"
    out.unlink(missing_ok=True)
    script = work / "probe.js"
    probe = (ROOT / "scripts/perf/probe.js").read_text()
    script.write_text(f"const PERF = {json.dumps({'phase': phase, **(extra or {})})};\n{probe}")
    env = dict(os.environ, DEPOSITTRAIL_DATA_DIR=str(data), DEPOSITTRAIL_PERF_OUT=str(out),
               DEPOSITTRAIL_PERF_SCRIPT=str(script),
               # No model runtime: these measure the app, and nothing should start one.
               DEPOSITTRAIL_OLLAMA_URL="http://127.0.0.1:1",
               DEPOSITTRAIL_OLLAMA_BIN=str(work / "no-ollama"),
               DEPOSITTRAIL_PERF_FILE=(extra or {}).get("file", ""))
    before = set(processes())
    load = os.getloadavg()[0]
    started = time.time()
    app = subprocess.Popen([APP], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    result = {"load": round(load, 1), "busy": load > BUSY_LOAD, "lines": []}
    peak = 0.0
    try:
        done_at = None
        while time.time() - started < limit:
            if app.poll() is not None:
                raise RuntimeError(f"the app ended early ({app.returncode})")
            lines = [json.loads(x) for x in out.read_text().splitlines()] if out.exists() else []
            result["lines"] = lines
            if any(x["kind"] == "error" for x in lines):
                raise RuntimeError(next(x["message"] for x in lines if x["kind"] == "error"))
            if phase == "import":
                mine, now = tree(app.pid, before)
                peak = max(peak, sum(now[p][1] for p in mine) / 1048576)
            if any(x["kind"] == "done" for x in lines):
                done_at = done_at or time.time()
                if time.time() - done_at >= after:
                    break
            time.sleep(0.25)
        else:
            raise RuntimeError("timed out")
        ready = next(x for x in result["lines"] if x["kind"] == "ready")
        result["start_ms"] = round(ready["at"] - started * 1000)
        if after:
            result["memory_after"] = {"seconds": after, **memory(app.pid, before)}
        if phase == "import":
            result["peak_resident_mb"] = round(peak, 1)
    finally:
        mine, _ = tree(app.pid, before)
        app.send_signal(signal.SIGTERM)
        app.wait(timeout=30)
        for pid in mine - {app.pid}:
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    return result


def bridge(data, port, sample=False):
    args = [TARGET / "release" / "dt-bridge", "--db", str(data), "--port", str(port)]
    server = subprocess.Popen(args + (["--sample"] if sample else []),
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def call(op, body=None):
        request = urllib.request.Request(
            f"http://127.0.0.1:{port}/call", json.dumps({"op": op, "args": body}).encode(),
            {"Content-Type": "application/json"})
        return json.load(urllib.request.urlopen(request, timeout=60))

    for _ in range(600):
        try:
            call("business_list")
            return server, call
        except OSError:
            time.sleep(0.2)
    server.kill()
    raise RuntimeError("the bridge did not start")


def bank_file(path, rows):
    with path.open("w") as out:
        out.write("Post Date,Description,Debit,Credit\n")
        for i in range(rows):
            out.write(f"12/{13 + i % 5}/2026,CARD PURCHASE {i},{1 + i % 900}.00,\n")


def copy(source, work, name):
    target = work / name
    shutil.rmtree(target, ignore_errors=True)
    shutil.copytree(source, target)
    return target


def measure(work, port, sizes, rows, only):
    work.mkdir(parents=True, exist_ok=True)
    results_file = work / "results.json"
    results = json.loads(results_file.read_text()) if results_file.exists() else {}

    def keep(name, value):
        results[name] = value
        results_file.write_text(json.dumps(results, indent=1))
        print(name, json.dumps(value)[:200], flush=True)

    sample = work / "sample"
    if not sample.exists():
        server, call = bridge(sample, port, sample=True)
        assert call("business_list"), "the sample did not load"
        server.terminate()
        server.wait()

    if "start" in only:
        runs = [launch(work, copy(sample, work, "run-start"), "start") for _ in range(5)]
        times = [r["start_ms"] for r in runs]
        keep("start", {"ms": times, "median_ms": statistics.median(times), "worst_ms": max(times),
                       "load": [r["load"] for r in runs], "visible": [r["lines"][0]["visible"] for r in runs]})
    if "idle" in only:
        r = launch(work, copy(sample, work, "run-idle"), "idle", after=60)
        keep("idle", {"load": r["load"], **r["memory_after"]})
    if "import" in only:
        data = work / "run-import"
        shutil.rmtree(data, ignore_errors=True)
        server, call = bridge(data, port)
        business = call("business_create", {"name": "Measured", "currency": "USD",
                        "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17"})["id"]
        server.terminate()
        server.wait()
        file = data / "bank.csv"
        bank_file(file, rows)
        r = launch(work, data, "import", {"business": business, "file": str(file)}, after=60, limit=1800)
        keep("import", {"load": r["load"], "bytes": file.stat().st_size,
                        "peak_resident_mb": r["peak_resident_mb"], "after": r["memory_after"],
                        **next(x for x in r["lines"] if x["kind"] == "import")})
    for size in sizes if "sections" in only else []:
        seeded = work / "seed" / f"bench-{size}"
        if not seeded.exists():
            subprocess.run([TARGET / "release" / "dt-cli", "bench-synthetic", str(work / "seed"), str(size)],
                           check=True, stdout=(work / f"engine-{size}.json").open("w"), stderr=subprocess.DEVNULL)
        r = launch(work, copy(seeded, work, "run-sections"), "sections", limit=1800)
        keep(f"sections-{size}", {"load": r["load"], "lines": r["lines"]})
    if "sections" in only:
        r = launch(work, copy(sample, work, "run-sections"), "sections")
        keep("sections-sample", {"load": r["load"], "lines": r["lines"]})


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("command", choices=["build", "measure"])
    parser.add_argument("--work", type=Path, default=TARGET / "perf-work")
    parser.add_argument("--port", type=int, default=7885)
    parser.add_argument("--sizes", type=int, nargs="*", default=[10_000, 100_000, 500_000])
    parser.add_argument("--rows", type=int, default=200_000)
    parser.add_argument("--only", nargs="*", default=["start", "idle", "import", "sections"])
    args = parser.parse_args()
    if sys.platform != "darwin":
        sys.exit("These measurements are written for macOS.")
    if args.command == "build":
        build()
    else:
        measure(args.work.resolve(), args.port, args.sizes, args.rows, args.only)


if __name__ == "__main__":
    main()

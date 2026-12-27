"""Runs a test again and again, many of them at once, each time with another seed.

    python tools/many-seeds.py umodex inside whatever_happens --first 1000 --seeds 320 --at-once 32
    python tools/many-seeds.py seekore live files_come_and_go --seeds 40 --at-once 8
    python tools/many-seeds.py umodex files --seeds 64                     # all tests of that program

Mistakes in the order of things show only in one of some hundred runs, and only while the computer is busy: two to three
times as many at once as it has processors are good. Each run is a process of its own. It gets its number as `SEED`, and does
other random things with it; what a test does with the same number is always the same, but not when.

The output of each run that failed is kept in the folder `--keep` (a new one if it isn't given).
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def build(crate, test):
    """The program with the tests, as a copy: another build doesn't get in the way of it."""
    what = ["--lib"] if test == "lib" else ["--test", test]
    r = subprocess.run(["cargo", "test", "-p", crate, *what, "--no-run", "--message-format=json"], cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    if r.returncode:
        sys.exit(r.returncode)
    # The program of the crate itself is built too, if it has one.
    made = [json.loads(l) for l in r.stdout.splitlines() if l.startswith("{")]
    exe = Path([m["executable"] for m in made if m.get("executable") and m["profile"]["test"]][-1])
    folder = Path(tempfile.mkdtemp(prefix="umodo-seeds-"))
    return folder, Path(shutil.copy(exe, folder / exe.name))


def run(exe, only, seed, limit):
    env = dict(os.environ, SEED=str(seed), SEEDS="1", RUST_BACKTRACE="0")
    try:
        r = subprocess.run([str(exe), *only, "--nocapture"], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=limit)
        return seed, r.returncode, r.stdout.decode("utf-8", "replace")
    except subprocess.TimeoutExpired as e:
        return seed, "it didn't end", (e.stdout or b"").decode("utf-8", "replace")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("crate")
    p.add_argument("test", help="the test program: the name of a file in tests/, or lib")
    p.add_argument("only", nargs="?", help="a part of the names of the tests to run")
    p.add_argument("--first", type=int, default=0, help="the first seed")
    p.add_argument("--seeds", type=int, default=100, help="how many")
    p.add_argument("--at-once", type=int, default=2 * (os.cpu_count() or 4))
    p.add_argument("--limit", type=float, default=600, help="seconds that one run may take")
    p.add_argument("--keep", type=Path, help="where the output of those that failed goes")
    a = p.parse_args()
    folder, exe = build(a.crate, a.test)
    start, failed = time.time(), []
    try:
        with ThreadPoolExecutor(a.at_once) as pool:
            runs = [pool.submit(run, exe, [a.only] if a.only else [], s, a.limit) for s in range(a.first, a.first + a.seeds)]
            for n, r in enumerate(as_completed(runs), 1):
                seed, code, text = r.result()
                if code:
                    a.keep = a.keep or Path(tempfile.mkdtemp(prefix="umodo-seeds-failed-"))
                    a.keep.mkdir(parents=True, exist_ok=True)
                    (a.keep / f"{seed}.txt").write_text(text, encoding="utf-8")
                    failed.append(seed)
                    lines = text.splitlines()
                    at = next((i for i, l in enumerate(lines) if "panicked at" in l), max(len(lines) - 2, 0))
                    print(f"seed {seed}: {code}: {' '.join(lines[at:at + 2])[:400]}", flush=True)
                if n % 100 == 0:
                    print(f"{n} of {a.seeds}, {len(failed)} failed, {time.time() - start:.0f} s", flush=True)
    finally:
        shutil.rmtree(folder, ignore_errors=True)
    print(f"{a.seeds} runs, {len(failed)} failed, {time.time() - start:.0f} s" + (f": {a.keep}" if failed else ""))
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()

r"""Compares seekore with the program Everything on a Windows PC: whether both know the same paths, and whether they find
as much. It says numbers only, never the name of a file, and what it writes down for a moment is deleted.

  cargo build --release -p seekore --example seek
  python crates/seekore/tools/with_everything.py <seek.exe> <es.exe> F: D: [--instance=1.5a]

es.exe is Everything's command line (https://www.voidtools.com/support/everything/command_line_interface/); Everything has
to be running. Files that came or went between the two readings differ; "of … looked at, … are there" says whether what
only one of them knows is on the disk.
"""
import os
import random
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

# As Everything writes it, and as Umodo does.
SEARCHES = [
    ('a', 'a'), ('png', 'png'), ('ext:jpg;png', 'ext:jpg;png'), ('*.rs', '*.rs'), ('size:>100mb', 'size:>100mb'), ('lib test', 'lib test'),
    ('path:windows dll', 'path:windows dll'), (r'regex:^img.*\.png$', r'regex:^img.*\.png$'), ('zzqx', 'zzqx'), ('!a ext:txt', '!a ext:txt'),
    ('"config json"', '"config json"'), ('a b c', 'a b c'), ('*.jpg size:<20kb', '*.jpg size:<20kb'), ('startwith:img', 'start:img'),
    ('endwith:.txt size:>1mb', 'end:.txt size:>1mb'), ('folder: node', '@folder node'),
]


def main():
    seek, es, *disks = [a for a in sys.argv[1:] if not a.startswith('--')]
    inst = [x for a in sys.argv[1:] if a.startswith('--instance=') for x in ('-instance', a[11:])]
    with tempfile.TemporaryDirectory(prefix='seekore-compare-') as tmp:
        ok = all([compare(seek, [es, *inst], d.rstrip('\\/'), Path(tmp)) for d in disks])
    print('PASS' if ok else 'FAIL')
    return 0 if ok else 1


def run(*args):
    r = subprocess.run([str(a) for a in args], capture_output=True)
    return r.stdout.decode('utf-8', 'replace')


def compare(seek, es, disk, tmp):
    index, theirs = tmp / f'{disk[0]}.index', tmp / f'{disk[0]}.txt'
    t0 = time.time()
    print(f'== {disk}', next((l for l in run(seek, 'scan', disk + '/', index).splitlines() if ' entries' in l), ''), f'({time.time() - t0:.1f} s)')
    run(*es, disk + '\\', '-export-txt', theirs)
    b = {x.rstrip('\\') for x in theirs.read_text(encoding='utf-8-sig', errors='replace').splitlines()}
    a = {x.split('\t')[0].replace('/', '\\').rstrip('\\') for x in run(seek, 'list', index).splitlines()}
    print(f'  {len(a)} paths here, {len(b)} in Everything, {len(a & b)} in both')
    wrong = 0
    for who, more in (('here', a - b), ('there', b - a)):
        some = random.sample(sorted(more), min(500, len(more)))
        there = sum(os.path.lexists('\\\\?\\' + x) for x in some)
        print(f'  only {who}: {len(more)}; of {len(some)} looked at, {there} are on the disk')
        # What only seekore says must be there, and what only Everything says must be gone.
        wrong += len(some) - there if who == 'here' else there
    lines = [l for l in run(seek, 'find', index, *[ours for _, ours in SEARCHES]).splitlines() if re.match(r'\s*[\d.]+ ms', l)]
    off = 0
    for (text, _), line in zip(SEARCHES, lines):
        ours = int(re.search(r'ms\s+(\d+)', line)[1])
        count = int(run(*es, '-get-result-count', disk + '\\', *([text] if '"' in text else text.split(' '))).strip() or -1)
        off += abs(ours - count) > max(20, count * 0.002)
        print(f'  {text:28} {ours:9} here in {line.split("ms")[0].strip():>6} ms, {count:9} in Everything')
    return wrong <= 5 and off == 0


if __name__ == '__main__':
    sys.exit(main())

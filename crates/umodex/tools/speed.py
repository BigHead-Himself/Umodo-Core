"""How fast is umodex with the real disks of this computer, and does it keep what it has said it wrote?

    python speed.py <umodex.exe> <an empty folder> <root> [<root> …] [--items=100000] [--seed=1]

1. reads the disks, and says things about many files of them, chosen at random (only in the given folder: the files are left
   alone); 2. searches, each several times; 3. ends the program hard while it writes, and looks for everything that was
   confirmed; 4. starts again with what was kept. It prints numbers, and no names of files.
"""
import json, os, random, subprocess, sys, threading, time

args = [a for a in sys.argv[1:] if not a.startswith("--")]
opts = dict(a[2:].split("=") for a in sys.argv[1:] if a.startswith("--"))
exe, folder, roots = args[0], args[1], args[2:]
want = int(opts.get("items", 100_000))
random.seed(int(opts.get("seed", 1)))
if os.path.isdir(folder) and os.listdir(folder):
    sys.exit(f"{folder} isn't empty")


class Program:
    def __init__(self):
        self.p = subprocess.Popen([exe, "--profile", folder, "--device", "speed", *(x for r in roots for x in ("--root", r)), "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        self.n, self.answers, self.new = 0, {}, threading.Condition()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for l in self.p.stdout:
            a = json.loads(l)
            with self.new:
                self.answers.setdefault(a.get("id"), []).append((time.perf_counter(), a))
                self.new.notify_all()

    def send(self, **q):
        self.n += 1
        self.p.stdin.write(json.dumps({"id": self.n, **q}, ensure_ascii=False) + "\n")
        self.p.stdin.flush()
        return self.n

    def wait(self, n, most=600):
        with self.new:
            if not self.new.wait_for(lambda: self.answers.get(n), most):
                sys.exit("no answer")
            return self.answers[n].pop(0)

    def ask(self, **q):
        t = time.perf_counter()
        at, a = self.wait(self.send(**q))
        if "error" in a:
            sys.exit(f"{next(iter(q))}: {a['error']}")
        return (at - t) * 1000, a

    def ready(self):
        t = time.perf_counter()
        while not self.ask(find="", rows=[0, 1])[1].get("ready", True):
            time.sleep(0.2)
        return time.perf_counter() - t

    def memory(self):
        q = f"(Get-Process -Id {self.p.pid}).PrivateMemorySize64" if os.name == "nt" else None
        if q:
            return int(subprocess.run(["powershell", "-NoProfile", "-Command", q], capture_output=True, text=True).stdout or 0) // 2**20
        return int(next(l for l in open(f"/proc/{self.p.pid}/status") if l.startswith("VmRSS")).split()[1]) // 1024


def total(a):
    return a.get("total", a.get("count"))


p = Program()
print(f"disks read for the first time: {p.ready():.1f} s, {p.memory()} MB")
_, a = p.ask(find="", rows=[0, 1])
every = total(a)
print(f"{every:,} files, folders and items")

# Files at random: rows somewhere in the list of all.
paths = []
while len(paths) < want and len(paths) < every:
    at = random.randrange(max(every - 200, 1))
    _, a = p.ask(find="file:", rows=[at, at + 200])
    paths += [r["path"] if "path" in r else r["file"] for r in a["rows"] if "path" in r or "file" in r]
paths = sorted(set(paths[:want]))
random.shuffle(paths)
t, each, gone = time.perf_counter(), [], set()
genres = ["jazz", "soul", "rock", "folk", "funk", "blues", "house"]
for i in range(0, len(paths), 1000):
    say = []
    for k, f in enumerate(paths[i:i + 1000]):
        n = i + k
        say.append({"file": f, "is": ["song", "photo", "paper"][n % 3], "set": {"rating": n // 3 % 6, "genre": genres[n * n % 7], "year": 1950 + n % 75}, "add": {"tag": [f"t{n % 50}"] + (["live"] if n % 10 == 0 else [])}})
    ms, a = p.ask(say=say)
    each.append(ms)
    gone |= {say[f["act"]]["file"] for f in a.get("failed", [])}
s = time.perf_counter() - t
print(f"said something about {len(paths) - len(gone):,} files in {s:.1f} s, {len(gone)} weren't there any more; 1,000 of them took "
      f"{sorted(each)[len(each) // 2]:.0f} ms (half of the times), {min(each):.0f} to {max(each):.0f} ms; {p.memory()} MB")
paths = [f for f in paths if f not in gone]
t = time.perf_counter()
l = [p.ask(say=[{"file": f, "add": {"tag": "again"}} for f in paths[i:i + 1000]])[0] for i in range(0, 10000, 1000)]
print(f"said something more about 1,000 of them in {sorted(l)[5]:.0f} ms")

searches = [
    ("a name", dict(find="report")), ("one letter", dict(find="a")), ("two words", dict(find="config json")), ("an ending and a size", dict(find="ext:jpg;png size:>1mb")),
    ("a pattern", dict(find=r"regex:^img_\d+")), ("all files, newest first", dict(find="file:", sort="modified desc")), ("all files, largest first", dict(find="file:", sort="size desc")),
    ("a tag", dict(find="#live")), ("kind and rating", dict(find="@song rating:>4")), ("the same, in order", dict(find="@song rating:>4", sort="year desc; name")),
    ("infos and names", dict(find="@photo rating:5 ext:png")), ("not", dict(find="@song !#live year:1980..1989")),
    ("all items in groups", dict(find="@song | @photo | @paper", group="genre; year by decade")), ("all files in groups", dict(find="file:", group="ext")),
    ("a formula", dict(find="@song", sort="=rating * 100 + year desc", show="rating; year; =size / 1mb")), ("infos as items", dict(find="@genre")), ("files of today", dict(find="file: dm:today")),
]
print(f"{'':32}{'found':>12}{'first':>10}{'then':>10}")
for name, q in searches:
    l = [p.ask(**q, rows=[0, 50]) for _ in range(5)]
    print(f"{name:32}{total(l[0][1]):>12,}{l[0][0]:>7.1f} ms{sorted(x[0] for x in l[1:])[1]:>7.1f} ms", flush=True)

# An open search hears of what is said, and of what is new on the disk.
w = p.send(watch="#speed-test")
p.wait(w)
l = []
for i in range(20):
    t = time.perf_counter()
    p.send(say=[{"file": paths[i], "add": {"tag": "speed-test"}}])
    l.append((p.wait(w)[0] - t) * 1000)
print(f"an open search shows what was said after {sorted(l)[10]:.1f} ms (half of them), {max(l):.1f} ms (the slowest)")

# The end comes while it writes.
sent, sure = [], 0
for i in range(400):
    sent.append(p.send(say=[{"file": paths[i * 50 + k], "set": {"crash": i * 50 + k}} for k in range(50)]))
while sum(1 for n in sent if p.answers.get(n)) < 100:
    time.sleep(0.001)
p.p.kill()
p.p.wait()
time.sleep(0.5)
sure = sum(1 for n in sent if p.answers.get(n)) * 50
t = time.perf_counter()
p = Program()
print(f"started again: ready after {p.ready():.1f} s, {p.memory()} MB")
_, a = p.ask(find="crash:*", rows=[0, 1])
print(f"ended hard while it wrote: {sure:,} acts were confirmed, {total(a):,} are there: {'good' if total(a) >= sure else 'SOME ARE LOST'}")
log = sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(folder) for f in fs if f.endswith(".jsonl"))
print(f"the logs: {log / 2**20:.0f} MB")
p.p.stdin.close()
p.p.wait(60)

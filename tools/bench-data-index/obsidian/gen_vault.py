"""Generate a synthetic Obsidian vault for indexing / query benchmarks.
usage: python -I gen_vault.py OUT_DIR N_NOTES [SEED]"""
import os, sys, random, datetime as dt
out, n = sys.argv[1], int(sys.argv[2]); seed = int(sys.argv[3]) if len(sys.argv) > 3 else 42
rng = random.Random(seed)
WORDS = ("alpha beta gamma delta river stone light shadow paper window market signal garden engine silver "
         "thread voice forest crane harbor lantern mirror orbit pattern quartz rhythm summit tunnel velvet "
         "wander yonder zephyr amber bridge canyon dune ember fable glacier hollow island jungle kettle").split()
TAGS = [f"t{i:02d}" for i in range(60)]
TAG_W = [1 / (i + 1) ** 0.9 for i in range(60)]          # Zipf-like: t00 most common
TYPES = ["book", "film", "article", "idea", "project"]
STATUS = ["inbox", "active", "done", "archived"]
MOODS = ["calm", "busy", "happy", "tired", "curious"]
base = dt.date(2023, 1, 1)
def day(lo, hi): return base + dt.timedelta(days=rng.randint(lo, hi))
def sentence(k=12): return " ".join(rng.choice(WORDS) for _ in range(k)).capitalize() + "."
def para(): return " ".join(sentence(rng.randint(8, 16)) for _ in range(rng.randint(3, 5)))
os.makedirs(os.path.join(out, "People"), exist_ok=True)
for p in range(500):
    with open(os.path.join(out, "People", f"Person {p:04d}.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"---\ntags: [person]\nrole: {rng.choice(['author','editor','friend'])}\n---\n# Person {p:04d}\n\n{para()}\n")
for i in range(n):
    folder = os.path.join(out, "Notes", f"{i // 100:03d}")
    os.makedirs(folder, exist_ok=True)
    tags = sorted(set(rng.choices(TAGS, weights=TAG_W, k=rng.randint(1, 3))))
    fm = [
        "---",
        f"tags: [{', '.join(tags)}]",
        f"type: {rng.choice(TYPES)}",
        f"status: {rng.choice(STATUS)}",
        f"rating: {rng.randint(2, 10) / 2}",
        f"progress: {rng.randint(0, 100)}",
        f"created: {day(0, 1400)}",
        f"due: {day(1300, 1500)}",
        f'author: "[[Person {rng.randint(0, 499):04d}]]"',
        "---",
    ]
    links = " ".join(f"[[Note {rng.randint(0, n - 1):05d}]]" for _ in range(4))
    tasks = []
    for t in range(5):
        done = rng.random() < 0.4
        tasks.append(f"- [{'x' if done else ' '}] {sentence(6)[:-1]} [due:: {day(1300, 1500)}]")
    body = [
        f"# Note {i:05d}", "",
        "## Summary", para() + f" See {links}. #topic/{rng.choice(WORDS)}", f"mood:: {rng.choice(MOODS)}", "",
        "## Details", para() + f" [effort:: {rng.randint(1, 5)}]", "", *tasks, "",
        "## Log", para(), "",
    ]
    with open(os.path.join(folder, f"Note {i:05d}.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(fm + body))
print("ok", n)

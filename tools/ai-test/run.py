"""Can a small model read, change and write Umodo's files?

    python tools/ai-test/run.py [--model claude-haiku-5-5] [--only read,change,write] [--files .umenu,.stak] [--times 1]
        [--keep <folder>]

read:   it gets one file and nothing about the formats, and answers questions about it.
change: it gets one file and nothing about the formats, and changes something in it. Everything else has to stay.
write:  it gets the pages in formats/ and writes a new file.

What it writes is checked with `cargo run -p umodo-formats --example formats -- check`, and then by a few lines below. If
that program finds something, the model gets to see it and may try once more, as an AI does that works with Umodo. It asks the model through the `claude` program, without tools, settings or memory: about 30 questions in all, and a minute or two."""
import argparse, concurrent.futures, copy, json, pathlib, re, shutil, subprocess, sys, tempfile, time

ROOT = pathlib.Path(__file__).resolve().parents[2]
FORMATS, EXAMPLES = ROOT / "formats", ROOT / "formats" / "examples"


def says(*words):
    """The answer has all of these in it, whatever stands around them."""
    return lambda a: all(str(w).lower() in json.dumps(a, ensure_ascii=False).lower() for w in words)


def no(a):
    return a is False or str(a).lower().startswith("no")


READ = {
    "Files.umenu": [
        ("Which file runs when Rename is clicked?", says("rename.py")),
        ("How many recently used files does it show at most?", says(8)),
        ("A recently used file is clicked while Ctrl is held. What is done then, in the words of the file?", says("umodo:select")),
        ("Which button is to the right of Copy?", says("paste")),
        ("Which button opens another menu, and which file is that menu in?", says("more", "more.umenu")),
    ],
    "Best songs.seek": [
        ("Which folder is searched, besides tags?", says("c:/music")),
        ("Which filter is turned on from the start?", says("this year")),
        ("Which hotkey opens it?", says("capslock+b")),
        ("Is a song found that has the tag live and a rating of 5?", no),
        ("Which info are the results put in groups by?", says("album")),
    ],
    "Explorer.ukeys": [
        ("What has to be done to get the large preview?", lambda a: says("space")(a) and re.search("twice|two|double|again", str(a).lower())),
        ("In which programs does the right mouse button not open the menu?", says("blender.exe", "photoshop.exe")),
        ("Which hotkey makes a new box in Idex now?", says("ctrl+enter")),
        ("What does typing ##date write?", lambda a: re.search(r"date|yyyy|today|\d{4}-\d\d-\d\d", str(a).lower())),
        ("Which of Idex's hotkeys was turned off?", lambda a: re.search("split.?box", str(a).lower())),
    ],
    "Timeline.draw": [
        ("What does the comment on the train say?", says("3.2 hours")),
        ("The id of the object that the train points at?", says("a1b2")),
        ("What is written in the circle? Only the text.", says("lisbon, 9 days")),
        ("How wide is the picture on the canvas?", says(240)),
        ("Is the free line equally wide everywhere?", no),
    ],
    "Trip report.stak": [
        ("What did the trip cost, and in which currency?", lambda a: re.search(r"1[.,]?250", str(a)) and re.search("eur|€", str(a).lower())),
        ("Which box is the box Timeline inside of?", says("costs")),
        ("The width of the photos can be set. Which values can it have at least and at most?", says(80, 400)),
        ("How many hours from Porto to Lisbon?", says(2.9)),
        ("Which files are shown beside each other?", says("budget.xlsx", "costs-chart.png")),
        ("Which paragraph stands under the title \"What was left\"?", says("hotels")),
    ],
    "Writing.uwork": [
        ("Which apps are beside each other in the window with tabs?", says("explorer", "idex")),
        ("What is above the empty area in the first of the two apps?", says("contents")),
        ("Which files are open as tabs in the area Page?", says("report.stak", "sources.stak")),
        ("Which sections does the panel on the right of the second app have?", says("space overview", "links")),
    ],
    "Short cut.cura": [
        ("From which second of talk.mp4 does its second part start?", says(61)),
        ("Which model warmed the skin tones?", says("opus")),
        ("What is written over the video 22.5 seconds in?", says("porto, july")),
        ("How many dB quieter is the music than its file?", says(12)),
        ("How much larger is the map at the end than at its start, as a factor?", says(1.3)),
    ],
    "Timeline.draw.tcore": [
        ("Who renamed the arrow, and what is it called now?", says("claude", "the train")),
        ("What was the arrow called before?", says("arrow-4")),
        ("How many seconds are there between the two steps?", says(7.5)),
        ("After which object did the arrow come in the list? Its id.", says("m2p7")),
    ],
    "pc-main 2026-12.jsonl": [
        ("Which tags does the song have at the end?", lambda a: says("1965")(a) and not says("live")(a)),
        ("Who took a tag away?", says("curator")),
        ("Which device wrote this?", says("pc-main")),
        ("How large is the song's file, in bytes?", says(61203441)),
    ],
    "Sort downloads.uwhen": [
        ("Which kind of files does it wait for, and in which folder?", says("pdf", "download")),
        ("Does it do anything at 23:30?", no),
        ("Does it do anything while the variable presenting is on?", no),
        ("Which file sorts them?", says("sort-pdf.py")),
    ],
    "Music.jinfo": [
        ("What does Nina Simone/Pastel Blues (1965)/10 - Sinnerman.flac get as title?", lambda a: str(a) == "Sinnerman" or says("sinnerman")(a) and not says(".flac")(a)),
        ("Which year does the album Pastel Blues get?", says(1965)),
        ("Does a song in a folder called bonus become an item?", no),
        ("Where is the picture of an album expected?", says("cover.jpg")),
    ],
}


def at(v, *path):
    for p in path:
        v = v[p]
    return v


def same_but(path, want):
    """Only what is at `path` is different, and `want` likes what is there now."""

    def f(old, new):
        old, new = copy.deepcopy(old), copy.deepcopy(new)
        *up, last = path
        got = at(new, *up)[last]
        at(old, *up)[last] = got
        if new != old:
            return "something else was changed too"
        return None if want(got) else f"at {'/'.join(map(str, path))}: {json.dumps(got)}"

    return f


def zip_added(old, new):
    panes = at(new, "layout", "beside", 1, "stacked")
    # In a pane of its own below the row, or at the top of the column that comes after it.
    row = next(i for i, x in enumerate(panes) if "row" in x)
    below = panes[row + 1]
    of = below["column"] if "column" in below else panes
    i = of.index(below) if of is panes else 0
    if of[i].get("button") != "Zip" or of[i].get("does") != "zip.py":
        return f"no Zip below the row: {json.dumps(panes)}"
    del of[i]
    return None if new == old else "something else was changed too"


def red_and_right(old, new):
    circle = at(new, "objects", 1)
    if circle["color"] != "#ff0000" or circle["points"] != [[180, 160], [220, 200], [180, 240], [140, 200]]:
        return f"the circle: {json.dumps(circle)}"
    old["objects"][1] = circle
    # When it was changed, and how often, may be noted too.
    for k in ("changed", "seq"):
        old[k] = new.get(k)
    return None if new == old else "something else was changed too"


def braga(old, new):
    i = next((i for i, x in enumerate(new) if "table" in x), None)
    if i is None or ["Porto", "Braga", "0.8"] != [str(c) for c in new[i]["table"][-1]]:
        return "no row about Braga at the end of the table"
    new[i]["table"].pop()
    j = next((j for j, x in enumerate(new) if x.get("text") == "We want to go back."), None)
    if j is None or new[j + 1].get("box") != "Timeline":
        return "the new paragraph isn't at the end of the box Costs"
    del new[j]
    return None if new == old else "something else was changed too"


def dropped(old, new):
    last = new[-1]
    if len(new) != len(old) + 1 or last.get("drop") not in ({"tag": ["1965"]}, {"tag": "1965"}) or last.get("item") != old[1]["item"]:
        return f"the last line: {json.dumps(last)}"
    if last.get("time", "") <= old[-1]["time"]:
        return "its time isn't later"
    return None if new[:-1] == old else "something else was changed too"


CHANGE = [
    ("Files.umenu", "Add a button called Zip that runs zip.py, right below the row with Copy and Paste.", zip_added),
    ("Best songs.seek", "Turn the filter about long ones on as well.", same_but(["search", "filters", 1, "on"], lambda v: v is True)),
    ("Explorer.ukeys", "F2 should no longer work while the program blender.exe is in front.", same_but(["keys", 0, "when"], lambda v: v[0] == {"area": "Explorer/Contents"} and v[1:] in ([{"not": {"app": "blender.exe"}}], [{"not": {"app": ["blender.exe"]}}]))),
    ("Timeline.draw", "Make the outline of the circle red (#ff0000) and move the circle 100 to the right.", red_and_right),
    ("Trip report.stak", "Add a last row to the table: from Porto to Braga, 0.8 hours. And add a paragraph \"We want to go back.\" at the end of the box Costs, before the box Timeline.", braga),
    ("Short cut.cura", "Make the music 6 dB louder than it is now.", same_but(["tracks", 2, "clips", 0, "gain"], lambda v: v == -6)),
    ("pc-main 2026-12.jsonl", "Add a line that says that the user took the tag 1965 away from the song on the same day at 10:00 UTC.", dropped),
    ("Sort downloads.uwhen", "It should run at any time of the day, but never while the variable gaming is on.", lambda old, new: None if sorted(json.dumps(x) for x in new["when"]) == ['{"not": {"variable": "gaming"}}', '{"not": {"variable": "presenting"}}'] and {**new, "when": 0} == {**old, "when": 0} else f"when: {json.dumps(new.get('when'))}"),
]


def flat(v):
    """All objects in a file, however deep."""
    if isinstance(v, dict):
        yield v
        for x in v.values():
            yield from flat(x)
    elif isinstance(v, list):
        for x in v:
            yield from flat(x)


def has(v, **want):
    """There is an object with these keys. A function is asked about the value."""
    want = {k.replace("_", "-"): w for k, w in want.items()}
    return any(all(k in o and (w(o[k]) if callable(w) else o[k] == w) for k, w in want.items()) for o in flat(v))


def need(**checks):
    return lambda v: "; ".join(k.replace("_", " ") for k, f in checks.items() if not f(v)) or None


def text(v):
    return json.dumps(v, ensure_ascii=False)


def kitchen(boxes, names):
    """Plan and Costs beside each other, and Notes below them, also if that isn't said."""
    top = boxes["stacked"][0] if "stacked" in boxes else boxes
    said = [names.get(b) for b in boxes["stacked"][1:]] if "stacked" in boxes else ["Notes"]
    return [names.get(b) for b in top["beside"]] == ["Plan", "Costs"] and top.get("widths") == [0.6, 0.4] and said == ["Notes"]


WRITE = [
    ("menu", [], "Images.umenu", "A menu called Images that opens at the mouse. A column of three buttons: \"Copy path\" runs copy-path.py, and copy-quoted.py if it is clicked while Ctrl is held; \"Shrink\" opens a menu to the side that has the two buttons 50% and 25%, both of which run shrink.py with the value percent 50 or 25; \"Delete\" runs delete.py. The accent color is #ff8800.", need(
        copy_path=lambda v: has(v, button="Copy path", does="copy-path.py", keys=[{"hotkey": "Ctrl+LMouse", "does": "copy-quoted.py"}]),
        shrink=lambda v: (has(v, button="Shrink") or has(v, menu_button="Shrink")) and has(v, doo="shrink.py", **{"with": {"percent": 50}}) and has(v, doo="shrink.py", **{"with": {"percent": 25}}),
        delete=lambda v: has(v, button="Delete", does="delete.py"),
        accent=lambda v: has(v, accent="#ff8800"),
        at_the_mouse=lambda v: v.get("place", {}).get("at") == "mouse")),
    ("menu", [], "Around.umenu", "A radial menu called Around that grows on both sides of the mouse like wings, with a button Back in its middle that runs back.py. On the left there are three steps: Cut, which runs cut.py; Copy, which runs copy.py, and beside it Copy path, which runs copy-path.py; and Paste, which runs paste.py. On the right there is one step, where an automenu shows up to 5 windows that windows.py finds.", need(
        wings=lambda v: v.get("type") == "wings" and has(v.get("center"), button="Back", does="back.py"),
        left=lambda v: [[p.get("button") for p in s.get("row", [s])] for f in v["left"] for s in f["steps"]] == [["Cut"], ["Copy", "Copy path"], ["Paste"]],
        right=lambda v: [[p.get("auto") for p in s.get("row", [s])] for f in v["right"] for s in f["steps"]] == [[v["autos"][0]["auto"]]],
        windows=lambda v: "windows.py" in text(v["autos"][0]["runs"]),
        five=lambda v: v["autos"][0].get("most") == 5 or has(v["right"], auto=lambda a: True, max=5))),
    ("seek", ["search"], "Photos 2026.seek", "A saved search called \"Photos 2026\": pictures in the folder D:/Photos that were changed in 2026, have a rating of 4 or more and don't have the tag private. Shown as cards, the best rated first, in groups by city.", need(
        folder=lambda v: "D:/Photos" in text(v["search"]),
        year=lambda v: re.search(r"dm:=?2026|modified:=?2026", text(v["search"])),
        rating=lambda v: re.search(r"rating:(>=4|4\.\.)", text(v["search"])),
        without_private=lambda v: re.search(r"#!private|!#private", text(v["search"])),
        pictures=lambda v: re.search(r"@picture|@image|@photo|ext:", text(v["search"])),
        cards=lambda v: v["view"].get("as") == "cards",
        best_first=lambda v: v["view"]["sort"][0] == "rating desc",
        groups=lambda v: "city" in text(v["view"]["group"]))),
    ("keys", [], "Mine.ukeys", "My hotkeys: Ctrl+Alt+N starts notepad.exe. Holding CapsLock and pressing the mouse wheel up runs volume-up.py, again and again while it is held. Typing \"mfg\" writes \"Mit freundlichen Grüßen\", but not in code.exe.", need(
        notepad=lambda v: has(v, hotkey="Ctrl+Alt+N", does=lambda d: "notepad.exe" in text(d)),
        wheel=lambda v: has(v, hotkey="CapsLock+WheelUp", does=lambda d: "volume-up.py" in text(d)),
        hotstring=lambda v: has(v, hotstring="mfg", does=lambda d: "Mit freundlichen Grüßen" in text(d), when=lambda w: "not" in text(w) and "code.exe" in text(w)))),
    ("when", ["search"], "Invoices.uwhen", "When a pdf or docx file whose name has \"invoice\" in it comes into the downloads folder, move-invoice.py runs with that file, but only on weekdays between 8 and 18 o'clock, and not again within the next 5 seconds.", need(
        waits_for=lambda v: all(w in text(v["on"]) for w in ("invoice", "pdf", "docx", "downloads")) and re.search(r"ext:(pdf;docx|docx;pdf)|\|", text(v["on"])),
        runs=lambda v: has(v["does"], doo="move-invoice.py", **{"with": lambda w: "{file}" in text(w)}),
        hours=lambda v: has(v["when"], hours=["08:00", "18:00"]),
        weekdays=lambda v: "days" in text(v["when"]),
        rest=lambda v: v.get("rest") in ("5s", 5))),
    ("jinfo", [], "_.jinfo", "It lies in a folder of films. Every file is called like \"Alien (1979).mkv\" and becomes an item of the kind film, with its title and year. For Alien (1979).mkv alone: a rating of 5, and the tag space.", need(
        each=lambda v: any("{title} ({year}).mkv" in str(e.get("files")) and e.get("item") == "film" and e.get("title") == "{title}" and e.get("infos", {}).get("year") == "{year}" for e in v["each"]),
        alien=lambda v: re.search(r'"Alien \((1979|\{year\})\).mkv"', text(v)) and re.search(r'"rating": 5', text(v)) and "space" in text(v))),
    ("stak", [], "Moving.stak", "A stak called Moving with two boxes. Rooms: a paragraph that says that the kitchen comes last, with the words \"comes last\" in bold; then a table with the columns Room and Boxes and the rows Kitchen 12 and Bath 3. To do: three checkboxes, Call the landlord (done), Rent a van, Pack.", need(
        boxes=lambda v: [x["box"] for x in v if "box" in x] == ["Rooms", "To do"],
        bold=lambda v: has(v, bold=lambda b: "comes last" in b),
        table=lambda v: any([[str(c) for c in r] for r in x["table"]] == [["Room", "Boxes"], ["Kitchen", "12"], ["Bath", "3"]] and x.get("header") is True for x in v if "table" in x),
        checkboxes=lambda v: [o["checkbox"] for o in flat(v) if "checkbox" in o] == [True, False, False] and all(w in text(v) for w in ("Call the landlord", "Rent a van", "Pack")))),
    ("stak", [], "Kitchen.stak", "A stak called Kitchen with three boxes. Plan and Costs are beside each other, Plan takes 60% of the width; Notes is below both. In Plan there is the picture plan.png on the left, and beside it two paragraphs on top of each other, each in a slot of its own: \"Sink at the window.\" and \"Oven at the wall.\". Costs embeds budget.xlsx. In Notes there is the title Paint, and under it the paragraph \"White.\".", need(
        boxes=lambda v: [x["box"] for x in v if "box" in x] == ["Plan", "Costs", "Notes"],
        page=lambda v: kitchen(v[0].get("boxes"), {x["id"]: x["box"] for x in v if "box" in x}),
        panes=lambda v: any("beside" in x["panes"] and isinstance(x["panes"]["beside"][0], str) and len(x["panes"]["beside"][1]["column"]) == 2 for x in v if "panes" in x),
        in_slots=lambda v: sum("slot" in x for x in v) == 3 and has(v, file="plan.png", slot=lambda s: True) and has(v, text="Oven at the wall.", slot=lambda s: True),
        budget=lambda v: has(v, file="budget.xlsx"),
        title=lambda v: any(a.get("title") == "Paint" and b.get("text") == "White." for a, b in zip(v, v[1:])))),
    ("draw", [], "Door.draw", "A drawing on a canvas: a red (#ff0000) arrow, 5 wide, from 100,100 to 300,200, and to its right a rectangle, 200 wide and 80 high, whose top left corner is at 320,160, with the text \"The door\" in it.", need(
        arrow=lambda v: has(v, object="arrow", points=[[100, 100], [300, 200]], color="#ff0000", width=5, arrow=True),
        rectangle=lambda v: has(v, points=lambda p: sorted(map(tuple, p)) == [(320, 160), (320, 240), (520, 160), (520, 240)], closed=True) and "The door" in text(v))),
    ("kiip", [], "Songs.kiip", "Two parts of songs, played one after the other with half a second of silence between them: from 1:10 to 2:05 of the YouTube video dQw4w9WgXcQ, called Never gonna; then the first 30 seconds of the song with the ISRC USPR36503030.", need(
        first=lambda v: has(v["play"], **{"from": 70, "to": 125}) and "youtube:dQw4w9WgXcQ" in text(v),
        second=lambda v: has(v["play"], to=30) and "isrc:USPR36503030" in text(v),
        silence=lambda v: v.get("between") == 0.5)),
    ("doo", [], "caption.py.udoo", "What caption.py takes and gives. It takes one or more pictures (png or jpg, those that are selected if nothing is given), a text that is needed, a size from 8 to 200 px that is 24 at first, and where the text goes: top or bottom, bottom if nothing is chosen. It gives the new files. It is good for menus and as a node, and wants to write files.", need(
        pictures=lambda v: has(v["inputs"], type="file", many=True, files=lambda f: sorted(f) == ["jpg", "png"], **{"from": "{selection}"}),
        a_text=lambda v: any(i.get("type", "text") == "text" and i.get("needed") is True for i in v["inputs"]),
        size=lambda v: has(v["inputs"], type="number", min=8, max=200, default=24, unit="px"),
        where=lambda v: has(v["inputs"], type="choice", choices=lambda c: [x if isinstance(x, str) else x["choice"] for x in c] == ["top", "bottom"], default="bottom"),
        gives=lambda v: has(v["outputs"], type="file", many=True),
        good_for=lambda v: sorted(v["good-for"]) == ["menu", "node"],
        asks=lambda v: v["asks"] == ["files:write"])),
    ("cura", [], "Teaser.cura", "An edit of 1280 x 720 at 25 pictures per second. First the first 5 seconds of intro.mp4, then talk.mp4 from 0:30 to 1:00 at double speed. Over it, from second 2 to second 4, the text \"Hello\" in the middle of the picture. music.mp3 plays from start to end, 10 dB quieter.", need(
        size=lambda v: v["size"] == [1280, 720] and v["fps"] in (25, "25", "25/1"),
        intro=lambda v: has(v["tracks"], length=5) and "intro.mp4" in text(v),
        talk=lambda v: has(v["tracks"], speed=2, length=15, **{"from": 30}),
        hello=lambda v: has(v["tracks"], start=2, length=2, text=lambda t: "Hello" in text(t), place=lambda p: p.get("at") == [640, 360]),
        music=lambda v: any("music.mp3" in text(c) and c.get("gain") == -10 and c.get("length", 20) == 20 for c in flat(v["tracks"])))),
    ("work", [], "Coding.uwork", "It is called Coding and opened with Win+3. On monitor 1 there is one maximized window: on the left, 30% wide, the app Explorer with its area Contents in C:/Code, and beside it, 70% wide, the app Idex with its area Page with C:/Code/notes.stak above an empty area, and the section Outline in a panel on Idex's right edge, 260 wide. On monitor 2 the program code.exe fills the right half.", need(
        hotkey=lambda v: re.fullmatch(r"Win\+(3|\[Digit3\])", v["hotkey"]),
        maximized=lambda v: has(v["windows"], monitor="1", state="maximized"),
        explorer=lambda v: has(v, app="Explorer", areas=lambda a: has(a, area="Contents", opens=lambda o: "C:/Code" in text(o))),
        idex=lambda v: has(v, app="Idex", areas=lambda a: a["stacked"][0].get("opens") == "C:/Code/notes.stak" and a["stacked"][1] == {}),
        panel=lambda v: has(v, app="Idex", panels=lambda p: p["right"][0]["size"] == 260 and p["right"][0]["sections"][0]["section"] == "Outline"),
        widths=lambda v: has(v, widths=[0.3, 0.7]),
        code=lambda v: has(v["windows"], app="code.exe", monitor="2", at=[0.5, 0], size=[0.5, 1]))),
    ("package", [], "manifest.json", "A plugin called Word count (its own name is word-count), version 0.2.0, for Umodo 1.5 or newer, by Kim under the MIT license. It is a Python program, code/count.py, on every system. It wants to read files. It brings a doo that counts the words of a file, and adds it to the menu of tabs (umodo:tab-menu) as \"Count words\". One setting: whether numbers count as words, which is off at first.", need(
        about_it=lambda v: (v.get("title"), v.get("package"), v.get("type"), v.get("version")) == ("Word count", "word-count", "plugin", "0.2.0"),
        core=lambda v: v.get("core") == ">=1.5",
        share=lambda v: v["share"].get("by") == "Kim" and v["share"].get("license") == "MIT",
        runs=lambda v: v["runs"].get("any") == ["python", "code/count.py"],
        asks=lambda v: v["asks"] == ["files:read"],
        doo=lambda v: any(d["name"].startswith("word-count:") for d in v["doos"]),
        adds=lambda v: has(v["adds"], to="umodo:tab-menu", title="Count words", does=lambda d: "word-count:" in text(d)),
        setting=lambda v: has(v["settings"], type="yes-no", default=False))),
]


def ask(model, prompt):
    system = "You work with files. Answer with exactly what is asked for, and nothing else."
    cmd = [shutil.which("claude"), "-p", "--model", model, "--safe-mode", "--no-session-persistence", "--tools", "", "--strict-mcp-config", "--output-format", "json", "--system-prompt", system]
    for again in range(3):
        r = subprocess.run(cmd, input=prompt, capture_output=True, text=True, encoding="utf-8", cwd=tempfile.gettempdir())
        try:
            a = json.loads(r.stdout)
            if not a.get("is_error"):
                return a["result"], a.get("usage", {})
        except ValueError:
            pass
        time.sleep(5 * (again + 1))
    sys.exit(f"claude doesn't answer: {r.stdout[-500:]} {r.stderr[-500:]}")


def file_of(answer):
    """What stands in the answer's block, or all of it."""
    m = re.search(r"```[a-z]*\n(.*?)\n?```", answer, re.S)
    # The tags are those of the question.
    return re.sub(r"^<file>\n|\n</file>$", "", (m[1] if m else answer).strip()) + "\n"


def lines(s):
    return [json.loads(x) for x in s.splitlines() if x.strip()]


def value(s, many):
    return lines(s) if many else json.loads(s)


def check(path):
    # `cargo run` was called once before, so that this doesn't build.
    r = subprocess.run([str(CHECKER), "check", str(path)], capture_output=True, text=True, encoding="utf-8")
    return [x.removeprefix(f"{path}: ") for x in r.stdout.splitlines()] if r.returncode else []


def read(model, file, questions, folder):
    s = (EXAMPLES / file).read_text(encoding="utf-8")
    q = "\n".join(f"{i}. {x[0]}" for i, x in enumerate(questions, 1))
    a, used = ask(model, f"This is the file \"{file}\" of a program that you don't know:\n\n<file>\n{s}</file>\n\nQuestions about it:\n\n{q}\n\nAnswer with one JSON object, {{\"1\": …, \"2\": …}}: as short as possible, yes or no as true or false.")
    try:
        got = json.loads(file_of(a))
    except ValueError:
        got = {}
    bad = [f"{x[0]} → {json.dumps(got.get(str(i)), ensure_ascii=False)}" for i, x in enumerate(questions, 1) if not (str(i) in got and x[1](got[str(i)]))]
    return len(questions), bad, used, []


def written(model, prompt, name, folder, test):
    """Lets the model write a file. Returns what is wrong with it, what was wrong at first, and the tokens."""
    used, first = {}, []
    for again in (False, True):
        a, u = ask(model, prompt)
        used = {k: used.get(k, 0) + v for k, v in u.items() if isinstance(v, int)}
        s = file_of(a)
        p = folder / (f"second {name}" if again else name)
        p.write_text(s, encoding="utf-8", newline="\n")
        bad = check(p)
        if not bad or again:
            break
        first = bad
        prompt += f"\n\nYou wrote:\n\n{s}\n\nThe program says about it:\n\n" + "\n".join(bad) + "\n\nAnswer with the whole corrected file."
    try:
        v = value(s, name.endswith((".stak", ".jsonl", ".boxy", ".tcore")))
        bad += [x for x in [test(v)] if x]
    except Exception as e:
        bad.append(f"{type(e).__name__}: {e}")
    return 1, bad[:5], used, first[:5]


def change(model, file, what, test, folder):
    s = (EXAMPLES / file).read_text(encoding="utf-8")
    old = value(s, file.endswith((".stak", ".jsonl")))
    prompt = f"This is the file \"{file}\" of a program that you don't know:\n\n<file>\n{s}</file>\n\n{what}\n\nChange nothing else. Answer with the whole new file."
    return written(model, prompt, file, folder, lambda v: test(copy.deepcopy(old), v))


def write(model, page, more, name, what, test, folder):
    pages = "\n\n".join((FORMATS / f"{p}.md").read_text(encoding="utf-8") for p in ["README", page, *more])
    return written(model, f"<pages>\n{pages}\n</pages>\n\nWrite the file \"{name}\":\n\n{what}\n\nAnswer with the file.", name, folder, test)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--model", default="claude-haiku-5-5")
    p.add_argument("--only", default="read,change,write")
    p.add_argument("--files", default="", help="only files that end like one of these")
    p.add_argument("--times", type=int, default=1)
    p.add_argument("--keep", help="where the files that it writes are kept")
    a = p.parse_args()
    global CHECKER
    built = subprocess.run(["cargo", "build", "-q", "-p", "umodo-formats", "--example", "formats", "--message-format=json"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    CHECKER = next(x["executable"] for x in map(json.loads, built.stdout.splitlines()) if x.get("executable"))
    keep = pathlib.Path(a.keep or tempfile.mkdtemp(prefix="umodo-ai-test-"))
    jobs = []
    for n in range(a.times):
        folder = keep / str(n + 1)
        folder.mkdir(parents=True, exist_ok=True)
        if "read" in a.only:
            jobs += [("read", f, lambda f=f, q=q, d=folder: read(a.model, f, q, d)) for f, q in READ.items()]
        if "change" in a.only:
            jobs += [("change", f, lambda f=f, w=w, t=t, d=folder: change(a.model, f, w, t, d)) for f, w, t in CHANGE]
        if "write" in a.only:
            jobs += [("write", x[2], lambda x=x, d=folder: write(a.model, *x, d)) for x in WRITE]
    jobs = [j for j in jobs if j[1].endswith(tuple(a.files.split(",")))]
    total, used = {}, {}
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        for (kind, name, _), (n, bad, u, first) in zip(jobs, pool.map(lambda j: j[2](), jobs)):
            t = total.setdefault(kind, [0, 0, 0])
            t[0] += n - len(bad) if kind == "read" else int(not bad and not first)
            t[1] += n
            t[2] += int(not bad and bool(first))
            for k, v in u.items():
                if isinstance(v, int):
                    used[k] = used.get(k, 0) + v
            print(f"{kind:7} {name:24} {'' if bad else 'good' if not first else 'good at the second try'}")
            for b in first:
                print(f"          at first: {b[:400]}")
            for b in bad:
                print(f"          {b[:400]}")
    print()
    for k, (g, n, second) in total.items():
        print(f"{k}: {g} of {n}" + (f", and {second} at the second try" if second else ""))
    print("tokens:", ", ".join(f"{k} {v}" for k, v in used.items() if v))
    if a.keep is None:
        shutil.rmtree(keep)


if __name__ == "__main__":
    main()

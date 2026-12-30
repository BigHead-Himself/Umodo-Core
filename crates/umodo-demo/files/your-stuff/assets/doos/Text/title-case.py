"""Writes a text as a title: "the harbor at night" becomes "The Harbor at Night"."""
import json
import sys

SMALL = {"a", "an", "and", "as", "at", "but", "by", "for", "in", "of", "on", "or", "the", "to", "with"}


def title(text):
    words = text.split(" ")
    out = []
    for n, word in enumerate(words):
        small = word.lower() in SMALL and 0 < n < len(words) - 1
        out.append(word.lower() if small else word[:1].upper() + word[1:])
    return " ".join(out)


given = json.load(sys.stdin)
print(json.dumps({"text": title(given.get("text", ""))}))

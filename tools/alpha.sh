#!/bin/bash
# The same as alpha.ps1, for Linux: a whole main folder with a made-up world in it, from programs that are built already.
#   bash tools/alpha.sh <folder to make> <folder with umodo, umodo-keys, umodo-pack, umodo-demo and the main apps>
# EMPTY=1: the same without the made-up world, as somebody gets it who starts with Umodo.
# umodo at its top starts it. `umodo setup`, once, lets it take hotkeys without asking for the password each time.
set -e
to=$1; built=$(realpath "$2"); version=${VERSION:-0.1.0}
if [ -n "$(ls -A "$to" 2>/dev/null)" ]; then
  [ -z "$EMPTY" ] && [ -f "$to/local/demo.txt" ] || { echo "$to isn't a made-up one" >&2; exit 1; }
  for p in /proc/[0-9]*/exe; do case "$(readlink "$p" 2>/dev/null)" in "$(realpath "$to")"/*) echo "It is running. Quit it first: $to/umodo quit" >&2; exit 1;; esac; done
  rm -rf "$to"
fi
if [ -n "$EMPTY" ]; then
  mkdir -p "$to"; printf '{"umodo":"main/1","core":"%s","keep":3}' "$version" > "$to/umodo.json"
else
  "$built/umodo-demo" "$to" > /dev/null
fi
code="$to/core/$(sed -n 's/.*"core": *"\([^"]*\)".*/\1/p' "$to/umodo.json")/code"
mkdir -p "$code"; cp "$built/umodo" "$built/umodo-keys" "$code/"; cp "$built/umodo" "$to/umodo"
for app in tracker calendar training mofoods umodo-drawdoo umodo-mindoo; do
  if [ -f "$built/$app" ]; then "$built/umodo-pack" "$built/$app" --to "$to" --version "$version"; else echo "without $app"; fi
done
echo "Umodo is in $to"

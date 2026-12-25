#!/bin/bash
# T2: builds the Skia test inside an older distribution, with this machine's own Rust, and says which glibc it needs.
# bash old-build.sh <short name> <image> [cargo options]   (needs podman; crates already fetched)
cd "$(dirname "$0")"; n=$1; image=$2; shift 2; rust=$(rustc --print sysroot); out=$HOME/skia-$n; mkdir -p "$out"
sudo podman run --rm --network host -v "$HOME/.cargo:/cargo" -v "$rust:/rust:ro" -v "$PWD:/src" -v "$out:/out" -w /src \
  -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/out -e PATH=/rust/bin:/usr/bin:/bin:/usr/sbin -e RUSTFLAGS="-C link-arg=-static-libgcc" "$image" bash -c "
  if command -v dnf >/dev/null; then dnf -q -y --enablerepo=crb install gcc-c++ libstdc++-static fontconfig-devel freetype-devel >/dev/null
  else apt-get -qq update; DEBIAN_FRONTEND=noninteractive apt-get -qq install -y curl g++ ca-certificates libfontconfig-dev libfreetype-dev >/dev/null; fi
  rm -f \$(find /usr/lib -name libstdc++.so)   # Skia's crate asks for -lstdc++: with only the .a left, it goes into the program
  cargo build --release --offline $*" > "$out/log.txt" 2>&1; echo "$n: build ended with $?"
b=$out/release/skia-floor; [ -f "$b" ] && { objdump -T "$b" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1; objdump -p "$b" | awk '/NEEDED/{printf "%s ", $2} END{print ""}'; stat -c '%s bytes' "$b"; }

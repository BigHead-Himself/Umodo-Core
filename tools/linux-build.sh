#!/bin/bash
# Builds programs of this workspace that start on every distribution since 2021
# (glibc 2.34): inside a Rocky Linux 9 container, with this machine's own Rust.
#   bash tools/linux-build.sh -p umodo-daemon [other cargo options]
# Needs podman. The programs land in target/rocky9/release.
set -e
cd "$(dirname "$0")/.."
rust=$(rustc --print sysroot); out=$PWD/target/rocky9; mkdir -p "$out"
cargo fetch --quiet
image=umodo-rocky9
sudo podman image exists $image || printf '%s\n' 'FROM docker.io/rockylinux/rockylinux:9' \
  'RUN dnf -q -y --enablerepo=crb install gcc-c++ libstdc++-static fontconfig-devel freetype-devel libxkbcommon-devel wayland-devel' \
  "RUN rm -f \$(find /usr/lib -name libstdc++.so)" | sudo podman build --network host -t $image -f - . > "$out/image.txt" 2>&1
# With only libstdc++'s .a left, it goes into the program.
sudo podman run --rm --network host -v "$HOME/.cargo:/cargo" -v "$rust:/rust:ro" -v "$PWD:$PWD" -w "$PWD" \
  -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR="$out" -e PATH=/rust/bin:/usr/bin:/bin:/usr/sbin -e RUSTFLAGS="-C link-arg=-static-libgcc" $image cargo build --release --offline "$@"
sudo chown -R "$(id -u):$(id -g)" "$out" "$HOME/.cargo"
for b in $(find "$out/release" -maxdepth 1 -type f -executable); do
  echo "$(basename "$b"): $(stat -c %s "$b") bytes, needs $(objdump -T "$b" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1) and$(objdump -p "$b" | awk '/NEEDED/ { printf " %s", $2 }')"
done

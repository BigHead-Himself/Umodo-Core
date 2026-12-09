#!/usr/bin/env bash
# Decoding several videos at once on this PC (ffmpeg, RTX 3060 / NVDEC, i5-11600K): frames a second in all.
# decode-bench.sh <folder with h264_1080.mp4 h264_2160.mp4 hevc_2160.mp4> <results.md>
set -u
D="$1"; OUT="$2"
run() { # label, count, ffmpeg args...
  local label="$1" n="$2"; shift 2
  local t0=$(date +%s%N)
  for i in $(seq "$n"); do ffmpeg -hide_banner -loglevel error -nostdin "$@" & done
  wait
  local t1=$(date +%s%N)
  local ms=$(( (t1 - t0) / 1000000 ))
  local fps=$(( 600 * n * 1000 / ms ))
  local per=$(( fps / n ))
  echo "| $label | $n | $ms | $fps | $per |" | tee -a "$OUT"
}
{
  echo "# Decoding several videos at once (decode-bench.sh)"
  echo
  echo "Each clip: 20 s, 30 frames a second (600 frames), made from one of the user's own renders. All copies start together; wall time until the last ends. ffmpeg $(ffmpeg -version | head -1 | cut -d' ' -f3)."
  echo
  echo "| Decoding | Videos at once | Wall ms | Frames a second in all | Per video |"
  echo "|---|---|---|---|---|"
} > "$OUT"
for n in 1 4 8 16; do run "1080p H.264, NVDEC, frames stay on the card" $n -hwaccel cuda -hwaccel_output_format cuda -i "$D/h264_1080.mp4" -f null -; done
for n in 1 4 8; do run "1080p H.264, D3D11VA (Windows' own), frames stay on the card" $n -hwaccel d3d11va -hwaccel_output_format d3d11 -i "$D/h264_1080.mp4" -f null -; done
for n in 1 4 8; do run "1080p H.264, NVDEC, copied to memory as RGBA" $n -hwaccel cuda -i "$D/h264_1080.mp4" -pix_fmt rgba -f null -; done
for n in 1 4; do run "1080p H.264, processor only" $n -i "$D/h264_1080.mp4" -f null -; done
for n in 1 2 4; do run "4K H.264, NVDEC, on the card" $n -hwaccel cuda -hwaccel_output_format cuda -i "$D/h264_2160.mp4" -f null -; done
for n in 1 2 4; do run "4K HEVC, NVDEC, on the card" $n -hwaccel cuda -hwaccel_output_format cuda -i "$D/hevc_2160.mp4" -f null -; done
for n in 1 2; do run "4K HEVC, NVDEC, copied to memory as RGBA" $n -hwaccel cuda -i "$D/hevc_2160.mp4" -pix_fmt rgba -f null -; done
for n in 1; do run "4K HEVC, processor only" $n -i "$D/hevc_2160.mp4" -f null -; done

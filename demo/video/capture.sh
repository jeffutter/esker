#!/usr/bin/env bash
# Record the Claude Code session into captures/claude/. Needs `esker`, `claude`, nix and ffmpeg.
#
#   PATH=/path/to/esker/bin:$PATH demo/video/capture.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
for tool in esker claude nix ffmpeg ffprobe python3; do
  command -v "$tool" >/dev/null || { echo "missing $tool" >&2; exit 1; }
done
agg=$(nix build nixpkgs#asciinema-agg --no-link --print-out-paths)
FONT_DIR=$(nix build nixpkgs#jetbrains-mono --no-link --print-out-paths)/share/fonts/truetype
export FONT_DIR PATH="$agg/bin:$PATH"

# A neutral folder: its path shows up on screen.
neutral=/private/tmp/esker-demo
rm -rf "$neutral"; mkdir -p "$neutral"
cp ../seed.sh ../env.sh "$neutral/"
"$neutral/seed.sh" >/dev/null

here=$PWD
rm -rf captures/claude
echo "capturing claude"
# The recorded shell starts in the neutral folder; env.sh moves it into the project.
(cd "$neutral" && python3 -I "$here/record.py" "$here/scripts/claude.py" "$here/captures/claude")

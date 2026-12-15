#!/usr/bin/env bash
# Build an empty project folder with the esker skill installed, in demo/.work. Starts from nothing.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
rm -rf "$here/.work"
mkdir -p "$here/.work/project/.claude/skills/esker"
git -C "$here/.work/project" init -q -b main
# The skill comes from the binary being demoed, so it always matches.
esker skill > "$here/.work/project/.claude/skills/esker/SKILL.md"
echo "seeded: $here/.work/project"

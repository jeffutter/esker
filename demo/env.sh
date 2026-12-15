# Sourced by seed.sh and the capture scripts. Drops the shell into the throwaway project.
DEMO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export DEMO_DIR
unset CLAUDECODE CLAUDE_CODE_CHILD_SESSION CLAUDE_CODE_SESSION_ID AI_AGENT
export GIT_CONFIG_GLOBAL=/dev/null
export PS1=$'\n$ '
cd "$DEMO_DIR/.work/project" 2>/dev/null || true

# `claude` as typed on screen, sandboxed: Haiku, no user settings, no MCP servers, only the tools
# a video needs, and only inside the throwaway project.
claude() {
  command claude --model claude-haiku-5-5 --tools "Bash,Skill,Write,Edit,Read" \
    --allowedTools "Bash(esker *)" "Bash(mv *)" "Bash(cp *)" "Bash(mkdir *)" "Write" "Edit" "Read" "Skill" \
    --permission-mode dontAsk --setting-sources project --strict-mcp-config \
    --append-system-prompt "Create the project in ./video and use relative paths. Draw the subject itself as detailed, illustrated SVG artwork (layered shapes, gradients and glow built from the style tokens, a scene with depth), not boxes and arrows. Run exactly one command per Bash call: never chain with ;, && or pipes, and never cd. No voice is configured: skip esker voice, keep the placeholder narration, and set tail_ms on each scene to reach the length asked for. Be brief." "$@"
}

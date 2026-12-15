"""Claude Code reads the esker skill, writes a two-scene project and renders it."""
COLS, ROWS = 80, 20
FONT_SIZE = 20
PROMPT = "Make a 10 second video that shows how a rainbow forms: sunlight enters a raindrop and splits into colours."

def run(t):
    t.run("source ./env.sh; PS1=$'\\n❯ '; clear")
    t.run("claude")
    # The folder has to be trusted once; this answers for it, out of sight.
    if t.wait_any(["trust this folder", "don't ask on"], 60) != "don't ask on":
        t.key("down")
        t.sleep(0.3)
        t.key("enter")
        t.wait("don't ask on", 60)
    t.sleep(1)
    t.show()
    t.mark("ask")
    t.sleep(0.8)
    t.type(PROMPT, 0.03)
    t.sleep(0.5)
    t.key("enter")
    # Each mark is the first sign of the next phase, so the video follows what Claude really does.
    # The screen is redrawn in pieces, so text on it is too unreliable to match; the files Claude
    # leaves behind are not.
    project = "/private/tmp/esker-demo/.work/project/video"
    t.wait_any(["Skill(", "Bash("], 120)
    t.mark("docs")
    # `esker init` writes a placeholder scene; it is Claude's own once the placeholder text is gone.
    t.wait_file(f"{project}/scenes/*/scene.ts", unless="say what this scene shows")
    t.mark("write")
    t.wait_file(f"{project}/out/*.png")
    t.mark("check")
    t.wait_file(f"{project}/out/video.mp4")
    t.mark("report")
    # The turn ends with "<verb> for 1m 30s . done 11:45 AM"; the verb changes.
    t.wait_re(r"\d+s.{0,3}done\d", 300, after=t.position())
    t.quiet(5, 120)
    t.sleep(1)

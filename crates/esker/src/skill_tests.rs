use std::path::Path;

use belay_skill::SkillState;

use super::skill;

#[test]
fn installed_skill_file_is_current() {
    let path = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../skills/esker/SKILL.md"
    ));
    let check = skill().check(path).expect("the skill generates");
    assert_eq!(
        check.state,
        SkillState::Current,
        "skills/esker/SKILL.md is stale: run `cargo run -p esker -- skill > skills/esker/SKILL.md`"
    );
}

#[test]
fn prose_commands_parse_against_the_cli() {
    belay_skill::testing::assert_prose_parses(&skill());
}

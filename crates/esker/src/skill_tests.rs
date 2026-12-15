use super::skill;

#[test]
fn prose_commands_parse_against_the_cli() {
    belay_skill::testing::assert_prose_parses(&skill());
}

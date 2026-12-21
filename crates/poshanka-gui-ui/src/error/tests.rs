use super::*;

#[test]
fn the_message_says_what_failed() {
    assert_eq!(
        RenderError("card size 0x99999 exceeds renderer limits".into()).to_string(),
        "render error: card size 0x99999 exceeds renderer limits"
    );
}

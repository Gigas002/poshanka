use super::*;

#[test]
fn errors_name_their_input() {
    let io = PoshankaError::Io {
        path: "/dev/shm".into(),
        source: std::io::Error::other("full"),
    };
    assert_eq!(io.to_string(), "failed to read /dev/shm: full");
    assert_eq!(
        PoshankaError::Render("card size 0x99999 exceeds renderer limits".into()).to_string(),
        "render error: card size 0x99999 exceeds renderer limits"
    );
}

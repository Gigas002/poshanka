use super::*;

#[test]
fn errors_say_what_failed() {
    let io = OverlayError::Io {
        path: "/dev/shm".into(),
        source: std::io::Error::other("no space"),
    };
    assert_eq!(io.to_string(), "failed to read /dev/shm: no space");
    assert_eq!(
        OverlayError::Protocol("read failed: broken pipe".into()).to_string(),
        "Wayland protocol error: read failed: broken pipe"
    );
    assert_eq!(
        OverlayError::from(wayland_client::ConnectError::NoCompositor).to_string(),
        "failed to connect to Wayland compositor: Could not find wayland compositor"
    );
}

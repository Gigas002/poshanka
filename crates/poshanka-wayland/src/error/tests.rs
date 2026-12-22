use super::*;

#[test]
fn errors_say_what_failed() {
    let missing = OverlayError::Missing {
        global: "zwlr_layer_shell_v1",
        reason: "not present".into(),
    };
    assert_eq!(
        missing.to_string(),
        "the compositor lacks zwlr_layer_shell_v1: not present"
    );
    assert_eq!(
        OverlayError::Shm("no space".into()).to_string(),
        "shared-memory buffer: no space"
    );
    assert_eq!(
        OverlayError::Protocol("read failed: broken pipe".into()).to_string(),
        "Wayland protocol error: read failed: broken pipe"
    );
    assert_eq!(
        OverlayError::from(wayland_client::ConnectError::NoCompositor).to_string(),
        "failed to connect to Wayland compositor: Could not find wayland compositor"
    );
}

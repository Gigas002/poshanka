use super::*;

#[test]
fn errors_name_their_input() {
    let io = Error::Io {
        path: "/etc/poshanka/theme.toml".into(),
        source: std::io::Error::other("denied"),
    };
    assert_eq!(
        io.to_string(),
        "failed to read /etc/poshanka/theme.toml: denied"
    );
    let color = Error::from(poshanka_gui_ui::parse_hex_rgba("#12").unwrap_err());
    assert_eq!(
        color.to_string(),
        "invalid color: expected `#RRGGBB` or `#RRGGBBAA` (a `#` and 6 or 8 hex digits)"
    );
}

#[test]
fn markup_parses_nested_tags_and_entities() {
    use super::{Attr, FontSlant, parse};

    let rich = parse("a <b>b<i>c</i></b> &amp; &#x41;", 10.0).expect("valid markup");
    assert_eq!(rich.text, "a bc & A");
    assert_eq!(rich.spans.len(), 2);
    assert_eq!(rich.spans[0].attr, Attr::Weight(700.0));
    assert_eq!(rich.spans[0].range, 2..4);
    assert_eq!(rich.spans[1].attr, Attr::Slant(FontSlant::Italic));
    assert_eq!(rich.spans[1].range, 3..4);
}

#[test]
fn markup_resolves_span_attributes() {
    use super::{Attr, TextBrush, parse};

    let rich = parse(
        r##"<span foreground="#ff8000" size="larger" weight="bold" underline="single">x</span>"##,
        10.0,
    )
    .expect("valid markup");
    assert!(rich.spans.contains(&super::Span {
        range: 0..1,
        attr: Attr::Brush(TextBrush {
            rgb: Some([0xff, 0x80, 0x00]),
            alpha: None,
        }),
    }));
    assert!(rich.spans.iter().any(|s| s.attr == Attr::Size(12.0)));
    assert!(rich.spans.iter().any(|s| s.attr == Attr::Weight(700.0)));
    assert!(rich.spans.iter().any(|s| s.attr == Attr::Underline(true)));
}

#[test]
fn markup_rejects_malformed_input() {
    use super::validate;

    assert!(validate("<b>unclosed").is_err());
    assert!(validate("<b><i>x</b></i>").is_err());
    assert!(validate("</b>").is_err());
    assert!(validate("<blink>x</blink>").is_err());
    assert!(validate("fish &chips").is_err());
    assert!(validate("<span unknown_attr='1'>ok</span>").is_ok());
}

#[test]
fn font_desc_splits_family_style_and_size() {
    use super::{FontDesc, FontSlant};

    let desc = FontDesc::parse("Noto Sans, Symbols Nerd Font Bold Italic 12");
    assert_eq!(desc.family.as_deref(), Some("Noto Sans, Symbols Nerd Font"));
    assert_eq!(desc.weight, Some(700.0));
    assert_eq!(desc.slant, Some(FontSlant::Italic));
    assert_eq!(desc.size_pt, Some(12.0));

    assert_eq!(
        FontDesc::parse("monospace").family.as_deref(),
        Some("monospace")
    );
}

/// The Desktop Notifications spec's body markup also has `<a href>` and
/// `<img src alt>`; a body using them must not fall back to showing its tags.
#[test]
fn markup_accepts_links_and_images_from_the_notification_spec() {
    use super::parse;

    let rich = parse(
        r#"See <a href="https://example.com/?a=1&amp;b=2">the page</a>: <img src="x.png" alt="a cat"/>"#,
        10.0,
    )
    .expect("valid markup");
    assert_eq!(rich.text, "See the page: a cat");

    // HTML-style `<img>` without the slash, and without alt text.
    let rich = parse(r#"<b>pic</b> <img src="file:///tmp/x.png"> done"#, 10.0).expect("valid");
    assert_eq!(rich.text, "pic  done");
}

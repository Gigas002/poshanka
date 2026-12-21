use super::apply_template;
use crate::molecules::card::testing::{test_card, test_style};
use crate::{FontContext, measure_card};

#[test]
fn template_escapes_markup_in_user_text() {
    let style = test_style();
    let mut notification = test_card();
    notification.summary = "a <b>bold</b> claim".into();
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.blocks[0].markup.contains("&lt;b&gt;"));
}

#[test]
fn body_is_escaped_when_body_markup_is_false() {
    let style = test_style();
    let mut notification = test_card();
    notification.body = "<b>bold</b> body".into();
    notification.body_markup = false;
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.blocks[1].markup.contains("&lt;b&gt;"));
}

#[test]
fn body_renders_as_raw_markup_when_body_markup_is_true_and_valid() {
    let style = test_style();
    let mut notification = test_card();
    notification.body = "<b>bold</b> body".into();
    notification.body_markup = true;
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.blocks[1].markup.contains("<b>bold</b>"));
    assert!(!computed.blocks[1].markup.contains("&lt;b&gt;"));
}

#[test]
fn body_falls_back_to_escaped_when_body_markup_is_malformed() {
    let style = test_style();
    let mut notification = test_card();
    // Unbalanced tag — not valid Pango markup.
    notification.body = "<b>unclosed bold".into();
    notification.body_markup = true;
    let font = FontContext::new(&style.font_name, style.font_size).expect("font");
    let computed = measure_card(&style, &notification, &font).expect("measure");
    assert!(computed.blocks[1].markup.contains("&lt;b&gt;"));
}

/// Placeholders are filled in one pass: text that a notification brings in
/// is never searched for placeholders itself.
#[test]
fn template_placeholders_in_notification_text_stay_literal() {
    let mut notification = test_card();
    notification.id = 42;
    notification.app_id = "chat".into();
    notification.summary = "type {body} or {id}".into();
    notification.body = "the {app_id} body".into();
    notification.body_markup = false;
    assert_eq!(
        apply_template(
            "{summary} | {body} | {app_id} #{id} {unknown}",
            &notification
        ),
        "type {body} or {id} | the {app_id} body | chat #42 {unknown}"
    );
    assert_eq!(apply_template("{{id}} {", &notification), "{42} {");
}

/// A body with the Desktop Notifications spec's links stays markup.
#[test]
fn a_body_with_links_is_kept_as_markup() {
    let mut notification = test_card();
    notification.body = r#"<a href="https://example.com">link</a>"#.into();
    notification.body_markup = true;
    let markup = apply_template("{body}", &notification);
    assert_eq!(markup, notification.body, "kept as markup, not escaped");
}

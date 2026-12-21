use std::path::Path;

use poshanka_gui_ui::{ProgressMode, TextAlign};

use super::{
    LoadedOverride, Settings, apply_layers, card_style_from_theme, load_overrides, resolve_layers,
};
use crate::config::{Config, FragmentConfig, OverrideType, UrgencyLevel};
use crate::theme::{FragmentTheme, Theme};

fn examples_dir() -> std::path::PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples")).to_path_buf()
}

fn load_examples() -> (Config, std::path::PathBuf, Theme) {
    let dir = examples_dir();
    let config_path = dir.join("config.toml");
    let config = Config::load(&config_path).unwrap();
    let theme = Theme::load(&dir.join("theme.toml")).unwrap();
    (config, config_path, theme)
}

// ── Settings::resolve — SubscriberSpec ─────────────────────────────────────────

#[test]
fn resolve_subscriber_spec_from_examples() {
    let (config, _, theme) = load_examples();
    let settings = Settings::resolve(&config, &theme).unwrap();
    let s = &settings.subscriber;
    assert_eq!(s.stack_gap, 10);
    assert_eq!(s.anchor, "bottom-right");
    assert_eq!(s.margin, 0);
    assert_eq!(s.layer, "overlay");
    assert_eq!(s.output, "");
    assert_eq!(s.exec.as_deref(), Some("scripts/notred-subscribe.sh"));
    assert_eq!(s.command.as_deref(), Some("notredctl"));
    assert!(s.socket.is_none());
}

// ── Settings::resolve — CardStyle ─────────────────────────────────────────────

#[test]
fn resolve_card_style_colors_from_examples() {
    let (config, _, theme) = load_examples();
    let settings = Settings::resolve(&config, &theme).unwrap();
    let c = &settings.card;
    // #285577ff → BGRA [0x77, 0x55, 0x28, 0xff]
    assert_eq!(c.background_bgra, [0x77, 0x55, 0x28, 0xff]);
    // #ffffffff → BGRA [0xff, 0xff, 0xff, 0xff]
    assert_eq!(c.foreground_bgra, [0xff, 0xff, 0xff, 0xff]);
    // #4c7899ff → BGRA [0x99, 0x78, 0x4c, 0xff]
    assert_eq!(c.border_bgra, [0x99, 0x78, 0x4c, 0xff]);
}

#[test]
fn resolve_card_style_layout_from_examples() {
    let (config, _, theme) = load_examples();
    let c = Settings::resolve(&config, &theme).unwrap().card;
    assert_eq!(c.font_name, "Noto Sans");
    assert!((c.font_size - 14.0).abs() < f64::EPSILON);
    assert_eq!(c.width, 300);
    assert_eq!(c.height, 100);
    assert_eq!(c.padding, 5);
    assert_eq!(c.margin, 10);
    assert_eq!(c.border_size, 2);
    assert_eq!(c.border_radius, 0);
    assert_eq!(c.text_alignment, TextAlign::Left);
    assert_eq!(c.summary_template, "<b>{summary}</b>");
    assert_eq!(c.body_template, "{body}");
    assert!(c.app_template.is_none());
    assert_eq!(c.icon_size, 64);
    assert_eq!(c.progress_mode, ProgressMode::Over);
}

#[test]
fn resolve_rejects_invalid_hex_color() {
    let (config, _, _) = load_examples();
    let raw_theme = r##"
[font]
name = "Noto Sans"
size = 14.0

[colors]
background = "not-a-color"
foreground = "#ffffffff"
border = "#4c7899ff"
progress = "#5588aaff"

[layout]
width = 300
height = 100
padding = 5
margin = 10

[border]
size = 2
radius = 0

[text]
alignment = "left"
summary = "<b>{summary}</b>"
body = "{body}"

[icons]
size = 64
position = "left"
theme = ""

[progress]
mode = "over"
"##;
    let theme: Theme = toml::from_str(raw_theme).unwrap();
    assert!(Settings::resolve(&config, &theme).is_err());
}

// ── card_style_from_theme (post-override) ─────────────────────────────────────

#[test]
fn card_style_from_merged_urgency_theme() {
    let (config, config_path, base) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, None, Some(&UrgencyLevel::Critical), None, None);
    let merged_theme = apply_layers(&base, &layers);
    let card = card_style_from_theme(&merged_theme).unwrap();
    // urgency/critical overrides background and border colors
    assert_eq!(card.background_bgra[2], 0xbf); // R byte of #bf616aff
    assert_eq!(card.background_bgra[1], 0x61); // G byte
}

// ── load_overrides ────────────────────────────────────────────────────────────

#[test]
fn load_overrides_returns_all_top_level_fragments() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();
    // examples/config.toml has 5 overrides: urgency/low, urgency/critical, apps/some_app,
    // category/email_arrived, desktop-entry/thunderbird
    assert_eq!(overrides.len(), 5);
}

#[test]
fn load_overrides_urgency_fragments_have_themes() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();
    for ov in &overrides {
        if ov.config.override_meta.kind == OverrideType::Urgency {
            assert!(
                ov.theme.is_some(),
                "urgency fragment {:?} should have a theme",
                ov.config.override_meta.level
            );
        }
    }
}

#[test]
fn load_overrides_app_fragment_has_nested_overrides() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();
    let app = overrides
        .iter()
        .find(|o| o.config.override_meta.kind == OverrideType::App)
        .expect("apps/some_app must be loaded");
    assert_eq!(app.nested.len(), 2);
    assert!(
        app.nested
            .iter()
            .all(|n| n.config.override_meta.kind == OverrideType::Urgency)
    );
}

// ── resolve_layers ────────────────────────────────────────────────────────────

#[test]
fn urgency_only_populates_base_urgency() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, None, Some(&UrgencyLevel::Critical), None, None);
    assert!(layers.base_urgency.is_some());
    assert_eq!(
        layers.base_urgency.unwrap().config.override_meta.level,
        Some(UrgencyLevel::Critical)
    );
    assert!(layers.app.is_none());
    assert!(layers.app_urgency.is_none());
}

#[test]
fn app_only_populates_app_layer() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, Some("some_app"), None, None, None);
    assert!(layers.base_urgency.is_none());
    assert_eq!(
        layers.app.unwrap().config.override_meta.name.as_deref(),
        Some("some_app")
    );
    assert!(layers.app_urgency.is_none());
}

#[test]
fn app_and_urgency_populates_all_three_layers() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    // some_app + Critical: all three layers should be populated
    let layers = resolve_layers(
        &overrides,
        Some("some_app"),
        Some(&UrgencyLevel::Critical),
        None,
        None,
    );
    assert!(
        layers.base_urgency.is_some(),
        "global urgency/critical should match"
    );
    assert!(layers.app.is_some(), "apps/some_app should match");
    assert!(
        layers.app_urgency.is_some(),
        "apps/some_app/urgency/critical should match"
    );
}

#[test]
fn app_with_unmatched_urgency_has_no_app_urgency() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    // apps/some_app has no urgency/normal sub-override
    let layers = resolve_layers(
        &overrides,
        Some("some_app"),
        Some(&UrgencyLevel::Normal),
        None,
        None,
    );
    assert!(layers.base_urgency.is_none());
    assert!(layers.app.is_some());
    assert!(layers.app_urgency.is_none());
}

#[test]
fn unknown_app_all_layers_none() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(
        &overrides,
        Some("unknown_app"),
        Some(&UrgencyLevel::Normal),
        None,
        None,
    );
    assert!(layers.base_urgency.is_none());
    assert!(layers.app.is_none());
    assert!(layers.app_urgency.is_none());
}

#[test]
fn no_context_all_layers_none() {
    let (config, config_path, _) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, None, None, None, None);
    assert!(layers.base_urgency.is_none());
    assert!(layers.app.is_none());
    assert!(layers.app_urgency.is_none());
}

fn override_with_fragment_theme(frag_toml: &str, theme_toml: &str) -> LoadedOverride {
    let config: FragmentConfig = toml::from_str(frag_toml).unwrap();
    let theme: FragmentTheme = toml::from_str(theme_toml).unwrap();
    LoadedOverride {
        config,
        theme: Some(theme),
        nested: vec![],
    }
}

#[test]
fn category_only_populates_base_category() {
    let overrides = vec![override_with_fragment_theme(
        r#"
[override]
type = "category"
name = "email.arrived"
"#,
        r##"
[colors]
background = "#000000ff"
"##,
    )];

    let layers = resolve_layers(&overrides, None, None, Some("email.arrived"), None);
    assert!(layers.base_category.is_some());
    assert!(layers.base_urgency.is_none());
    assert!(layers.base_desktop_entry.is_none());
    assert!(layers.app.is_none());

    // non-matching category name → no match
    let layers = resolve_layers(&overrides, None, None, Some("email.other"), None);
    assert!(layers.base_category.is_none());
}

#[test]
fn desktop_entry_only_populates_base_desktop_entry() {
    let overrides = vec![override_with_fragment_theme(
        r#"
[override]
type = "desktop-entry"
name = "thunderbird"
"#,
        r##"
[colors]
background = "#000000ff"
"##,
    )];

    let layers = resolve_layers(&overrides, None, None, None, Some("thunderbird"));
    assert!(layers.base_desktop_entry.is_some());
    assert!(layers.base_category.is_none());
    assert!(layers.base_urgency.is_none());

    let layers = resolve_layers(&overrides, None, None, None, Some("firefox"));
    assert!(layers.base_desktop_entry.is_none());
}

#[test]
fn category_theme_is_applied_over_base() {
    let overrides = vec![override_with_fragment_theme(
        r#"
[override]
type = "category"
name = "email.arrived"
"#,
        r##"
[colors]
background = "#123456ff"
"##,
    )];
    let (config, _, base) = load_examples();
    let _ = config;

    let layers = resolve_layers(&overrides, None, None, Some("email.arrived"), None);
    let merged = apply_layers(&base, &layers);
    assert_eq!(merged.colors.background, "#123456ff");
    // untouched keys keep base values
    assert_eq!(merged.colors.foreground, base.colors.foreground);
}

#[test]
fn app_wins_over_category_and_desktop_entry() {
    // Precedence: base → base_urgency → base_category → base_desktop_entry → app → app_urgency
    let category = override_with_fragment_theme(
        r#"
[override]
type = "category"
name = "email.arrived"
"#,
        r##"
[colors]
background = "#111111ff"
"##,
    );
    let desktop_entry = override_with_fragment_theme(
        r#"
[override]
type = "desktop-entry"
name = "thunderbird"
"#,
        r##"
[colors]
background = "#222222ff"
"##,
    );
    let app = override_with_fragment_theme(
        r#"
[override]
type = "app"
name = "thunderbird"
"#,
        r##"
[colors]
background = "#333333ff"
"##,
    );
    let overrides = vec![category, desktop_entry, app];
    let (_, _, base) = load_examples();

    let layers = resolve_layers(
        &overrides,
        Some("thunderbird"),
        None,
        Some("email.arrived"),
        Some("thunderbird"),
    );
    assert!(layers.base_category.is_some());
    assert!(layers.base_desktop_entry.is_some());
    assert!(layers.app.is_some());

    let merged = apply_layers(&base, &layers);
    // `app` is applied last among these three, so it wins.
    assert_eq!(merged.colors.background, "#333333ff");
}

// ── apply_layers ──────────────────────────────────────────────────────────────

#[test]
fn urgency_low_colors_applied() {
    let (config, config_path, base) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, None, Some(&UrgencyLevel::Low), None, None);
    let merged = apply_layers(&base, &layers);
    assert_eq!(merged.colors.background, "#2e3440ff");
    assert_eq!(merged.colors.border, "#4c566aff");
    // keys absent in urgency/low fragment keep base values
    assert_eq!(merged.colors.foreground, "#ffffffff");
    assert_eq!(merged.colors.progress, "#5588aaff");
    // non-color sections unchanged
    assert_eq!(merged.font.name, "Noto Sans");
    assert_eq!(merged.layout.width, 300);
}

#[test]
fn urgency_critical_colors_applied() {
    let (config, config_path, base) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, None, Some(&UrgencyLevel::Critical), None, None);
    let merged = apply_layers(&base, &layers);
    assert_eq!(merged.colors.background, "#bf616aff");
    assert_eq!(merged.colors.border, "#d08770ff");
}

#[test]
fn app_urgency_layers_stack_in_specificity_order() {
    // some_app + Critical:
    //   base theme       → background = #285577ff
    //   base urgency     → background = #bf616aff (critical red)
    //   app              → background = #285577ff (app resets to its base color)
    //   app urgency      → background = #bf616aff (most specific: critical within app)
    let (config, config_path, base) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(
        &overrides,
        Some("some_app"),
        Some(&UrgencyLevel::Critical),
        None,
        None,
    );
    assert!(layers.base_urgency.is_some());
    assert!(layers.app.is_some());
    assert!(layers.app_urgency.is_some());

    let merged = apply_layers(&base, &layers);
    // app urgency (most specific) wins
    assert_eq!(merged.colors.background, "#bf616aff");
    assert_eq!(merged.colors.border, "#d08770ff");
}

#[test]
fn no_layers_returns_base_unchanged() {
    let (config, config_path, base) = load_examples();
    let overrides = load_overrides(&config, &config_path).unwrap();

    let layers = resolve_layers(&overrides, None, None, None, None);
    let merged = apply_layers(&base, &layers);
    assert_eq!(merged.colors.background, base.colors.background);
    assert_eq!(merged.font.name, base.font.name);
}

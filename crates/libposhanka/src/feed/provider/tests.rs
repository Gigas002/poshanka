use super::*;
use crate::model::SubscriberSpec;

#[test]
fn a_feed_needs_a_script_or_a_command() {
    assert!(!ProviderSpec::default().has_feed());
    let exec = ProviderSpec {
        exec: Some("feed.sh".into()),
        ..ProviderSpec::default()
    };
    assert!(exec.has_feed());
    let command = ProviderSpec {
        command: Some("notredctl".into()),
        ..ProviderSpec::default()
    };
    assert!(command.has_feed());
}

#[test]
fn the_provider_comes_from_the_config() {
    let spec = SubscriberSpec {
        stack_gap: 1,
        anchor: "top-right".into(),
        margin: 2,
        layer: "overlay".into(),
        output: String::new(),
        exec: Some("feed.sh".into()),
        command: Some("notredctl".into()),
        socket: Some("/run/n.sock".into()),
    };
    assert_eq!(
        ProviderSpec::from(&spec),
        ProviderSpec {
            exec: Some("feed.sh".into()),
            command: Some("notredctl".into()),
            socket: Some("/run/n.sock".into()),
        }
    );
}

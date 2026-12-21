use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;

use poshanka_core::FeedSignal;

use super::*;
use crate::testing::notification;

#[test]
fn without_a_feed_there_is_no_news() {
    assert!(ChannelFeed::new(None).take().is_empty());
}

#[test]
fn the_feed_hands_over_everything_sent_and_quiets_its_wakeup() {
    let (mut wake_tx, wake_rx) = UnixStream::pair().unwrap();
    wake_rx.set_nonblocking(true).unwrap();
    let mut polled = wake_rx.try_clone().unwrap();
    let (tx, rx) = mpsc::sync_channel(4);
    let mut feed = ChannelFeed::new(Some((wake_rx, rx)));

    tx.send(FeedSignal::Items(vec![notification(1, "one")]))
        .unwrap();
    tx.send(FeedSignal::Reload).unwrap();
    wake_tx.write_all(&[1, 1]).unwrap();

    assert_eq!(
        feed.take(),
        [
            FeedSignal::Items(vec![notification(1, "one")]),
            FeedSignal::Reload
        ]
    );
    assert!(feed.take().is_empty());
    let err = polled.read(&mut [0u8; 1]).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock, "drained");
}

#[test]
fn actions_run_the_provider_s_command() {
    let dir = tempfile::tempdir().unwrap();
    let calls = dir.path().join("calls");
    let command = dir.path().join("notredctl");
    std::fs::write(
        &command,
        format!("#!/bin/sh\necho \"$*\" >> '{}'\n", calls.display()),
    )
    .unwrap();
    std::fs::set_permissions(&command, std::fs::Permissions::from_mode(0o755)).unwrap();
    let spec = ProviderSpec {
        command: Some(command.to_string_lossy().into_owned()),
        socket: Some("/run/n.sock".into()),
        ..ProviderSpec::default()
    };

    run_action(&spec, ProviderAction::Close(1));
    run_action(&spec, ProviderAction::Activate(2));
    run_action(&spec, ProviderAction::Input(3, "touch"));
    assert_eq!(
        std::fs::read_to_string(&calls).unwrap(),
        "--socket /run/n.sock close 1\n--socket /run/n.sock activate 2\n--socket /run/n.sock input 3 touch\n"
    );

    // A failing command is logged, not fatal.
    run_action(&ProviderSpec::default(), ProviderAction::Close(4));
}

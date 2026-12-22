use std::io::Read;

/// The handler only writes to the socket: raising SIGINT makes it readable
/// and the process goes on.
#[test]
fn a_signal_makes_the_descriptor_readable() {
    let stop = super::stop_signals().expect("handlers installed");
    let mut socket = std::os::unix::net::UnixStream::from(stop);
    // raise(3) delivers SIGINT to this thread, whose handler is ours, before it returns.
    signal_hook::low_level::raise(signal_hook::consts::SIGINT).expect("raised");
    socket.read_exact(&mut [0u8; 1]).unwrap();
}

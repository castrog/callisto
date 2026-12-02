use std::io;

use super::{advise, note_once};

#[test]
fn a_message_prints_once_and_a_different_one_prints_again() {
    assert!(note_once("note: unit-test message A".into()));
    assert!(!note_once("note: unit-test message A".into()));
    assert!(note_once("note: unit-test message B".into()));
}

/// `advise` writes its text as given, and returns nothing a caller could propagate when the stream fails.
#[test]
fn advise_writes_as_given_and_ignores_a_failing_stream() {
    struct Closed;
    impl io::Write for Closed {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    let mut written = Vec::new();
    advise(&mut written, format_args!("note: {}\n", 1));
    assert_eq!(written, b"note: 1\n");
    advise(&mut Closed, "lost");
}

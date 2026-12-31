//! How long answers take where they leave the machine that gives them: from the packets that `tcpdump` saw there. What
//! the way to the visitors takes is not in it, and what a request waits for on the machine is.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::time::Duration;

/// What begins a file of `tcpdump` whose times are in nanoseconds.
const NANOSECONDS: u32 = 0xa1b2_3c4d;

/// The type of a TLS record with what the two sides say to each other.
const SAID: u8 = 0x17;

/// More than the records of TLS that are no request have. Every request of the visitors is longer.
const LEAST_REQUEST: usize = 120;

/// A request that was answered.
#[derive(Clone, Copy, Debug)]
pub struct Answered {
    /// The port of the visitor's connection.
    pub port: u16,
    /// How many requests came over that connection before it.
    pub before: usize,
    /// From the last packet of the request to the first of the answer.
    pub time: Duration,
}

/// What is known of one connection.
#[derive(Default)]
struct Seen {
    /// Up to where its requests were seen, in the numbers of TCP.
    until: Option<u32>,
    requests: usize,
    /// When the request came that has no answer yet.
    asked: Option<Duration>,
}

/// The first `N` bytes of `bytes` from `at` on.
fn part<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    *bytes.get(at..).and_then(<[u8]>::first_chunk).unwrap()
}

/// The answers in `capture`, a file of `tcpdump` from an Ethernet device, of the server at `port` over TLS, whose
/// visitors ask over IPv4 and send the next request on a connection only once they have the answer.
pub fn answers(capture: &[u8], port: u16) -> Vec<Answered> {
    assert_eq!(u32::from_le_bytes(part(capture, 0)), NANOSECONDS);
    let (mut connections, mut answers) = (BTreeMap::<u16, Seen>::new(), Vec::new());
    let mut rest = capture.get(24..).unwrap();
    while !rest.is_empty() {
        let [seconds, nanoseconds, kept, length] =
            [0, 4, 8, 12].map(|at| u32::from_le_bytes(part(rest, at)));
        let (packet, others) = rest.get(16..).unwrap().split_at(kept as usize);
        rest = others;
        let now = Duration::new(seconds.into(), nanoseconds);
        let tcp = 14 + usize::from(part::<1>(packet, 14)[0] & 15) * 4;
        let [from, to] = [0, 2].map(|at| u16::from_be_bytes(part(packet, tcp + at)));
        let number = u32::from_be_bytes(part(packet, tcp + 4));
        let [head, flags] = part(packet, tcp + 12);
        let said = tcp + usize::from(head >> 4) * 4;
        let length = length as usize - said;
        if to == port && flags & 2 != 0 {
            // A new connection, maybe from a port that an earlier one had.
            connections.insert(from, Seen::default());
        } else if to == port && length >= LEAST_REQUEST && packet.get(said) == Some(&SAID) {
            let seen = connections.entry(from).or_default();
            let until = number.wrapping_add(u32::try_from(length).unwrap());
            // One that is sent again ends no later than what was seen.
            if seen
                .until
                .is_none_or(|before| until.wrapping_sub(before).cast_signed() > 0)
            {
                *seen = Seen {
                    until: Some(until),
                    requests: seen.requests + 1,
                    asked: Some(now),
                };
            }
        } else if from == port && length > 0 {
            let seen = connections.entry(to).or_default();
            answers.extend(seen.asked.take().map(|asked| Answered {
                port: to,
                before: seen.requests - 1,
                time: now.checked_sub(asked).unwrap(),
            }));
        }
    }
    answers
}

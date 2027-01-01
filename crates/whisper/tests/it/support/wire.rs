//! How long answers take where they leave the machine that gives them: from the packets that `tcpdump` saw there. What
//! the way to the visitors takes is not in it, and what a request waits for on the machine is.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::time::Duration;

/// What begins a file of `tcpdump` whose times are in nanoseconds.
const NANOSECONDS: u32 = 0xa1b2_3c4d;

/// The types of the first TLS record of a visitor, and of those with what the two sides say to each other.
const HELLO: u8 = 0x16;
const SAID: u8 = 0x17;

/// More than the records of TLS that are no request have. Every request of the visitors over TLS is longer.
const LEAST_REQUEST: usize = 200;

/// The same for answers: a server also says how it uses a connection.
const LEAST_ANSWER: usize = 100;

/// Where the random number of a visitor begins in the record that opens a connection over TLS.
const RANDOM: usize = 11;

/// A request that was answered.
#[derive(Clone, Debug)]
pub struct Answered {
    /// The number of its connection, among those that were opened.
    pub connection: usize,
    /// What its visitor said first over that connection, as much of it as the capture kept: over TLS the random number,
    /// and otherwise the request. The visitor's address and port may have been changed on the way.
    pub beginning: Vec<u8>,
    /// How many requests came over that connection before it.
    pub before: usize,
    /// From the last packet of the request to the first of the answer.
    pub time: Duration,
}

/// What is known of one connection.
#[derive(Default)]
struct Seen {
    connection: usize,
    beginning: Vec<u8>,
    /// The number of TCP that it began with.
    first: u32,
    /// Whether it is encrypted, once the visitor has said something.
    encrypted: Option<bool>,
    /// Up to where everything that the visitor sent has arrived, in the numbers of TCP.
    until: u32,
    /// The parts that arrived while one before them was missing: where each begins and ends, and whether it asks.
    early: Vec<(u32, u32, bool)>,
    /// Up to where the server has answered, once it has said something.
    answered: Option<u32>,
    requests: usize,
    /// When the last part of the request came that has no answer yet.
    asked: Option<Duration>,
}

/// Whether `one` is after `other`, in the numbers of TCP, which begin again after the largest.
const fn after(one: u32, other: u32) -> bool {
    one.wrapping_sub(other).cast_signed() > 0
}

impl Seen {
    /// Takes a part of what the visitor sends, and says whether one that asks is complete now that was not before: this
    /// one, or one that came before what was sent before it.
    fn arrived(&mut self, begin: u32, end: u32, asks: bool) -> bool {
        self.early.push((begin, end, asks));
        let mut asked = false;
        while let Some(at) =
            { self.early.iter() }.position(|(begin, ..)| !after(*begin, self.until))
        {
            let (_, end, asks) = self.early.swap_remove(at);
            if after(end, self.until) {
                self.until = end;
                asked |= asks;
            }
        }
        asked
    }
}

/// The first `N` bytes of `bytes` from `at` on.
fn part<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    *bytes.get(at..).and_then(<[u8]>::first_chunk).unwrap()
}

/// The answers in `capture`, a file of `tcpdump` from an Ethernet device, of the server at `port`, whose
/// visitors ask over IPv4, over TLS or not, and send the next request on a connection only once they have the answer.
pub fn answers(capture: &[u8], port: u16) -> Vec<Answered> {
    assert_eq!(u32::from_le_bytes(part(capture, 0)), NANOSECONDS);
    let (mut connections, mut answers) = (BTreeMap::<u16, Seen>::new(), Vec::new());
    let mut opened = 0;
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
        // Ethernet fills up short packets, and those too long for the head of IP say 0 there.
        let length = match u16::from_be_bytes(part(packet, 16)) {
            0 => length as usize,
            length => 14 + usize::from(length),
        };
        let length = length - said;
        if to == port && flags & 2 != 0 {
            // The packet that opens a connection may also come twice, the second time after a request.
            if { connections.get(&from) }.is_some_and(|seen| seen.first == number) {
                continue;
            }
            // A new connection, maybe from a port that an earlier one had.
            let seen = Seen {
                connection: opened,
                first: number,
                until: number.wrapping_add(1),
                ..Seen::default()
            };
            opened += 1;
            connections.insert(from, seen);
        } else if to == port && length > 0 {
            // One that was opened before anybody looked is not known.
            let Some(seen) = connections.get_mut(&from) else {
                continue;
            };
            let first = packet.get(said).copied();
            // What was sent later may arrive before it.
            if number == seen.first.wrapping_add(1) {
                let encrypted = first == Some(HELLO);
                seen.encrypted = Some(encrypted);
                let kept = packet.len().min(said + length);
                let begin = said + if encrypted { RANDOM } else { 0 };
                seen.beginning = packet.get(begin..kept).unwrap_or_default().to_vec();
            }
            let asks = match seen.encrypted {
                Some(true) => length >= LEAST_REQUEST && first == Some(SAID),
                Some(false) => true,
                None => false,
            };
            // One that is sent again completes nothing, and one that was lost before does.
            let end = number.wrapping_add(u32::try_from(length).unwrap());
            if seen.arrived(number, end, asks) {
                // What comes before the answer belongs to the same request.
                seen.requests += usize::from(seen.asked.is_none());
                seen.asked = Some(now);
            }
        } else if from == port && length > 0 {
            let Some(seen) = connections.get_mut(&to) else {
                continue;
            };
            // What was lost on the way is sent again, maybe while the next request arrives.
            let end = number.wrapping_add(u32::try_from(length).unwrap());
            if seen.answered.is_some_and(|before| !after(end, before)) {
                continue;
            }
            seen.answered = Some(end);
            if seen.encrypted == Some(true) && length < LEAST_ANSWER {
                continue;
            }
            answers.extend(seen.asked.take().map(|asked| Answered {
                connection: seen.connection,
                beginning: seen.beginning.clone(),
                before: seen.requests - 1,
                time: now.checked_sub(asked).unwrap(),
            }));
        }
    }
    answers
}

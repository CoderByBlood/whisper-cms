//! What the clock of the reference tests makes of the packets that the machine saw (`support/wire.rs`): however they come,
//! each request is counted once, and its time is from its last packet to the first of its answer.
#![cfg(unix)]

use std::time::Duration;

use crate::wire::answers;

const SERVER: u16 = 8443;
const VISITOR: u16 = 50_000;

/// Records of TLS: one that opens a connection, and one with what is said over it.
const OPENING: u8 = 0x16;
const SAID: u8 = 0x17;

/// A file as `tcpdump` writes it, whose packets come a millisecond apart.
struct Capture {
    file: Vec<u8>,
    packets: u32,
}

impl Capture {
    fn new() -> Self {
        let mut file = 0xa1b2_3c4d_u32.to_le_bytes().to_vec();
        file.resize(24, 0);
        Self { file, packets: 0 }
    }

    /// A packet with `length` bytes that begin with `first`, at `number` of what its sender says.
    fn packet(mut self, ports: [u16; 2], number: u32, flags: u8, first: u8, length: u16) -> Self {
        self.packets += 1;
        let mut packet = vec![0; 14];
        packet.extend([0x45, 0]);
        packet.extend((40 + length).to_be_bytes());
        packet.resize(34, 0);
        packet.extend(ports.map(u16::to_be_bytes).concat());
        packet.extend(number.to_be_bytes());
        packet.extend([0; 4]);
        packet.extend([0x50, flags]);
        packet.resize(54, 0);
        if length > 0 {
            packet.push(first);
        }
        // Ethernet fills up what is short, and only the head of what is long is kept.
        let whole = (54 + u32::from(length)).max(60);
        let kept = whole.min(90);
        packet.resize(kept as usize, 0);
        for value in [1, self.packets * 1_000_000, kept, whole] {
            self.file.extend(value.to_le_bytes());
        }
        self.file.extend(packet);
        self
    }

    /// The visitor opens a connection, and begins to count at `number`.
    fn opens(self, number: u32) -> Self {
        self.packet([VISITOR, SERVER], number, 2, 0, 0)
    }

    fn visitor(self, number: u32, first: u8, length: u16) -> Self {
        self.packet([VISITOR, SERVER], number, 0x10, first, length)
    }

    fn server(self, number: u32, length: u16) -> Self {
        self.packet([SERVER, VISITOR], number, 0x10, SAID, length)
    }

    /// The number of each request that was answered, and the milliseconds that it took.
    fn times(&self) -> Vec<(usize, u128)> {
        let all = answers(&self.file, SERVER).into_iter();
        all.inspect(|one| assert_eq!(one.port, VISITOR))
            .map(|one| (one.before, one.time.as_millis()))
            .collect()
    }
}

/// A connection over TLS that is open, whose visitor goes on at 501 and whose server at 3,001.
fn open() -> Capture {
    let begun = Capture::new().opens(0).visitor(1, OPENING, 500);
    begun.server(1, 3_000)
}

#[test]
fn each_request_takes_from_its_last_packet_to_the_first_of_its_answer() {
    let seen = open()
        .visitor(501, SAID, 1_400)
        .visitor(1_901, SAID, 300)
        .server(3_001, 1_400)
        .server(4_401, 1_400)
        .visitor(2_201, SAID, 300)
        .visitor(2_501, SAID, 0)
        .server(5_801, 1_400);
    assert_eq!(seen.times(), [(0, 1), (1, 2)]);
}

#[test]
fn a_connection_without_tls_is_measured_too() {
    let seen = Capture::new().opens(0).visitor(1, b'G', 90).server(1, 90);
    assert_eq!(seen.times(), [(0, 1)]);
}

#[test]
fn small_packets_about_the_connection_are_neither_requests_nor_answers() {
    let seen = open()
        .visitor(501, SAID, 40)
        .server(3_001, 40)
        .visitor(541, SAID, 300)
        .server(3_041, 40)
        .server(3_081, 1_400);
    assert_eq!(seen.times(), [(0, 2)]);
}

#[test]
fn a_request_that_overtakes_what_was_sent_before_it_counts_once_both_are_there() {
    let seen = open()
        .visitor(541, SAID, 300)
        .visitor(501, SAID, 40)
        .server(3_001, 1_400)
        .visitor(841, SAID, 300)
        .server(4_401, 1_400);
    assert_eq!(seen.times(), [(0, 1), (1, 1)]);
}

#[test]
fn an_opening_in_two_parts_may_arrive_in_the_wrong_order() {
    let seen = Capture::new()
        .opens(0)
        .visitor(1_401, 0, 400)
        .visitor(1, OPENING, 1_400)
        .server(1, 3_000)
        .visitor(1_801, SAID, 300)
        .server(3_001, 1_400);
    assert_eq!(seen.times(), [(0, 1)]);
}

#[test]
fn what_is_sent_again_is_neither_a_request_nor_an_answer() {
    let seen = open()
        .visitor(501, SAID, 300)
        .opens(0)
        .server(3_001, 1_400)
        .visitor(501, SAID, 300)
        .visitor(801, SAID, 300)
        .server(3_001, 1_400)
        .server(4_401, 1_400);
    assert_eq!(seen.times(), [(0, 2), (1, 2)]);
}

#[test]
fn the_numbers_of_tcp_begin_again_after_the_largest() {
    let seen = Capture::new()
        .opens(u32::MAX - 100)
        .visitor(u32::MAX - 99, b'G', 300)
        .server(u32::MAX - 50, 300)
        .visitor(200, b'G', 300)
        .server(249, 300);
    assert_eq!(seen.times(), [(0, 1), (1, 1)]);
}

#[test]
fn a_port_that_is_used_again_is_another_connection_and_one_opened_earlier_is_not_known() {
    let seen = Capture::new()
        .visitor(9_000, SAID, 300)
        .server(7_000, 1_400)
        .opens(0)
        .visitor(1, b'G', 300)
        .server(1, 300)
        .opens(70_000)
        .visitor(70_001, b'G', 300)
        .server(80_001, 300);
    assert_eq!(seen.times(), [(0, 1), (0, 1)]);
    let opened: Vec<_> = answers(&seen.file, SERVER)
        .into_iter()
        .map(|one| one.opened)
        .collect();
    let at = |milliseconds: u64| Duration::from_millis(1_000 + milliseconds);
    assert_eq!(opened, [at(3), at(6)]);
}

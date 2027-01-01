//! Contract tests of the HTTP/2 clients (specs/019-ingress-controller research R23): what they tell of a
//! server that does not do as it should.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::{self, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ClientConfig, ServerConfig, ServerConnection, StreamOwned};
use testkit::certificates::TestAuthority;
use testkit::http::Connection;
use testkit::http2::{Frames, Http2, Windows, frame, kind};

const HOST: &str = "example.com";

/// A server that says `text` to everyone over TLS, and leaves once it has heard something; and how a
/// client encrypts for it.
fn saying(text: Vec<u8>) -> (SocketAddr, Arc<ClientConfig>) {
    let authority = TestAuthority::new().unwrap();
    let pair = authority.valid(&[HOST]).unwrap();
    let chain = CertificateDer::pem_slice_iter(pair.chain().as_bytes()).map(Result::unwrap);
    let key = PrivateKeyDer::from_pem_slice(pair.key().expose()).unwrap();
    let mut config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(chain.collect(), key)
        .unwrap();
    config.alpn_protocols = vec![b"h2".to_vec()];
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let session = ServerConnection::new(Arc::clone(&config)).unwrap();
            let mut stream = StreamOwned::new(session, stream.unwrap());
            // The client may be gone already.
            let _ = stream.read(&mut [0; 1_000]);
            let _ = stream.write_all(&text).and_then(|()| stream.flush());
            // It hears what follows, so that the client reads everything before the end.
            let soon = Some(Duration::from_millis(300));
            stream.sock.set_read_timeout(soon).unwrap();
            while stream.read(&mut [0; 1_000]).is_ok_and(|read| read > 0) {}
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
    });
    let client = authority.client(rustls::ALL_VERSIONS, &["h2"]).unwrap();
    (address, client)
}

#[test]
fn a_server_that_cannot_be_reached_or_does_not_encrypt_is_an_error() {
    let (address, client) = saying(Vec::new());
    assert!(Http2::open(address, "no name", &client, Windows::DEFAULT).is_err());
    let nobody = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .unwrap();
    assert!(Http2::open(nobody, HOST, &client, Windows::DEFAULT).is_err());
    let stranger = TestAuthority::new().unwrap();
    let stranger = stranger.client(rustls::ALL_VERSIONS, &["h2"]).unwrap();
    assert!(Http2::open(address, HOST, &stranger, Windows::DEFAULT).is_err());
    // What was agreed on is known of encrypted connections only.
    let encrypted = Connection::encrypted(address, HOST, &client).unwrap();
    assert!(encrypted.session().is_some());
    let plain = Connection::open(address).unwrap();
    assert!(plain.session().is_none());
    plain.reset().unwrap();
}

/// Where somebody passes one connection on to `server`, who gives the first thing that the client said.
fn between(server: SocketAddr) -> (SocketAddr, JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let passing = thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let mut server = TcpStream::connect(server).unwrap();
        let mut first = vec![0; 4_096];
        let length = client.read(&mut first).unwrap();
        first.truncate(length);
        server.write_all(&first).unwrap();
        let (mut asks, mut answers) = (client.try_clone().unwrap(), server.try_clone().unwrap());
        thread::spawn(move || io::copy(&mut asks, &mut answers));
        thread::spawn(move || io::copy(&mut server, &mut client));
        first
    });
    (address, passing)
}

/// In the record that opens a connection over TLS, the random number follows 11 bytes that say what it is.
#[test]
fn a_connection_is_known_by_what_its_client_says_first() {
    let (address, client) = saying(frame(kind::SETTINGS, 0, 0, &[]));
    let (way, first) = between(address);
    let browser = Http2::open(way, HOST, &client, Windows::DEFAULT).unwrap();
    assert_eq!(browser.beginning().bytes(), &first.join().unwrap()[11..43]);

    let (way, first) = between(address);
    let encrypted = Connection::encrypted(way, HOST, &client).unwrap();
    let beginning = encrypted.beginning();
    assert_eq!(beginning.bytes(), &first.join().unwrap()[11..43]);
    assert_ne!(beginning.bytes(), browser.beginning().bytes());

    let mut plain = Connection::open(address).unwrap();
    let beginning = plain.beginning();
    assert_eq!(beginning.bytes(), b"");
    plain.send("one").unwrap();
    plain.send("two").unwrap();
    assert_eq!(beginning.bytes(), b"one");
}

#[test]
fn an_answer_that_breaks_off_is_an_error() {
    let begun = [
        frame(kind::SETTINGS, 0, 0, &[]),
        // 200, and a body that does not end.
        frame(kind::HEADERS, 0x4, 1, &[0x88]),
        frame(kind::DATA, 0, 1, b"half"),
    ]
    .concat();
    let (address, client) = saying(begun);
    let browser = Http2::open(address, HOST, &client, Windows::DEFAULT).unwrap();
    assert!(browser.ask("GET", "https://example.com/", &[]).is_err());
    // The connection is gone.
    assert!(browser.ask("GET", "https://example.com/", &[]).is_err());
}

#[test]
fn a_request_that_cannot_be_sent_is_an_error() {
    let (address, client) = saying(frame(kind::SETTINGS, 0, 0, &[]));
    let browser = Http2::open(address, HOST, &client, Windows::DEFAULT).unwrap();
    for wrong in ["a b", "/without/a/host"] {
        assert!(browser.ask("GET", wrong, &[]).is_err(), "{wrong}");
    }
}

#[test]
fn frames_are_read_until_the_server_leaves() {
    let said = [
        frame(kind::SETTINGS, 0, 0, &[]),
        frame(kind::PING, 0, 0, &[1; 8]),
    ];
    let (address, client) = saying(said.concat());
    let mut frames = Frames::open(address, HOST, &client, &[]).unwrap();
    let read = frames.rest().unwrap();
    assert_eq!(read.len(), 2);
    assert!(read.iter().any(|frame| frame.content == [1; 8]));
}

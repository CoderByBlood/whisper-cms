//! Who is told what, for every combination of grants and every event of WhisperCMS
//! (specs/081-plugin-events US4, SC-006).

use domain::extension::{Capability, EventName};

use crate::support::telling::{Plugin, bus, counter, emitting, ran, request, shop, viewed};

#[test]
fn only_what_is_granted_is_told() {
    use Capability::{EmitEvents, ObserveRequests};
    let names: Vec<_> = EventName::ALL.iter().map(|one| one.as_str()).collect();
    let mut seen = 0;
    for number in 0..8_u8 {
        let [may_emit, may_see, may_hear] = [1, 2, 4].map(|bit| number & bit != 0);
        let when = |may: bool, capability| if may { vec![capability] } else { vec![] };
        let of_shop = [when(may_emit, EmitEvents), when(may_see, ObserveRequests)].concat();
        let of_counter = when(may_hear, ObserveRequests);
        let plugins = [
            Plugin {
                granted: &of_shop,
                ..shop("acme/shop", &names)
            },
            Plugin {
                granted: &of_counter,
                ..counter("beta/stats")
            },
        ];
        let sandbox = emitting(&[("acme/shop", &[&viewed(5)])]);
        let bus = bus(&plugins, sandbox);
        bus.started();
        request(&bus);
        bus.stopping();
        let mut expected = Vec::new();
        // Started first, and stopping last, as they are in the life of a server.
        let events = [
            EventName::SystemStarted,
            EventName::RequestReceived,
            EventName::ContentResolved,
            EventName::ResponseAnswering,
            EventName::ResponseSent,
            EventName::SystemStopping,
        ];
        assert_eq!(events.len(), EventName::ALL.len());
        for event in events {
            if event.of_a_request() && !may_see {
                continue;
            }
            expected.push(("acme/shop".to_owned(), event.to_string()));
            if may_emit && (may_hear || !event.of_a_request()) {
                seen += 1;
                let told = format!("{event} > acme/shop:viewed");
                expected.push(("beta/stats".to_owned(), told));
            }
        }
        assert_eq!(ran(bus.sandbox(), &plugins), expected, "{number:03b}");
    }
    assert_eq!(seen, 2 + 2 + 2 + 6);
}

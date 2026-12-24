//! Which plugins fit each other (specs/081-plugin-events research R4, US5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::{Settled, settle, subscriptions};
use domain::extension::{ExtensionKind, ExtensionVersion, HostRequirement, Manifest, Need};
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, Mismatch, PluginEventName, PluginSubscription,
    ValueName, ValueUse,
};

use crate::support::packages::extension;
use crate::support::telling::{Plugin, counter, load, shop};

fn shape(values: &[(&str, &str)]) -> EventShape {
    let values = values.iter();
    let values = values.map(|(name, of)| {
        let of = ValueUse::parse(of).unwrap();
        (ValueName::new(name).unwrap(), of)
    });
    EventShape::new(values).unwrap()
}

fn manifest(id: &str, kind: ExtensionKind) -> Manifest {
    Manifest::new(
        extension(id),
        ExtensionVersion::parse("1.0.0").unwrap(),
        kind,
        HostRequirement::parse("^0.3.3").unwrap(),
    )
    .unwrap()
}

/// The plugin `id`, which emits `x` and listens to these.
fn plugin(id: &str, listens: &[(&str, Need)]) -> Manifest {
    let mut plugin = manifest(id, ExtensionKind::Plugin);
    let name = LocalEventName::new("x").unwrap();
    plugin.emits.insert(name, Declaration::default());
    for (event, need) in listens {
        let subscription = PluginSubscription {
            need: *need,
            ..PluginSubscription::default()
        };
        let event = PluginEventName::parse(event).unwrap();
        plugin.listens.insert(event, subscription);
    }
    plugin
}

fn without(settled: &Settled) -> Vec<String> {
    settled.without.iter().map(ToString::to_string).collect()
}

/// What is wrong when `acme/b` uses `used` of the event that `acme/a` declares as `product.viewed`.
fn wrong(event: &str, used: &[(&str, &str)], need: Need) -> Settled {
    let mut emitter = manifest("acme/a", ExtensionKind::Plugin);
    let declared = Declaration {
        shape: shape(&[("price", "number"), ("note", "text?"), ("tags", "text[]")]),
        description: None,
    };
    let name = LocalEventName::new("product.viewed").unwrap();
    emitter.emits.insert(name, declared);
    let mut subscriber = manifest("acme/b", ExtensionKind::Plugin);
    let subscription = PluginSubscription {
        shape: shape(used),
        need,
    };
    let event = PluginEventName::parse(event).unwrap();
    subscriber.listens.insert(event, subscription);
    settle([&subscriber, &emitter])
}

#[test]
fn what_is_declared_and_used_alike_fits_and_new_values_harm_nobody() {
    for used in [
        &[][..],
        &[("price", "number")],
        &[("tags", "text[]?"), ("note", "text?")],
    ] {
        let settled = wrong("acme/a:product.viewed", used, Need::Required);
        assert_eq!(settled, Settled::default());
    }
}

#[test]
fn each_mismatch_names_both_plugins_the_event_and_each_value() {
    let event = "acme/a:product.viewed";
    let cases = [
        (
            "acme/gone:x",
            &[][..],
            "the plugin that sends it is not installed, or not loaded",
            "install `acme/gone`, and make sure that it has no problem of its own",
        ),
        (
            "acme/a:product.viewd",
            &[],
            "that plugin does not declare this event",
            "did you mean `acme/a:product.viewed`?",
        ),
        (
            "acme/a:zzz",
            &[],
            "that plugin does not declare this event",
            "install versions of `acme/a` and `acme/b` that fit each other",
        ),
        (
            event,
            &[("cost", "number"), ("price", "text"), ("note", "text")],
            "the event has no value `cost`; `note` may be missing, and is used as if it were always \
             there; `price` is `number`, and not `text`",
            "install versions of `acme/a` and `acme/b` that fit each other",
        ),
    ];
    for (event, used, why, help) in cases {
        let settled = wrong(event, used, Need::Required);
        assert_eq!(without(&settled), ["acme/b"]);
        let unfit = settled.unfit.first().unwrap();
        let text =
            format!("the plugin `acme/b` needs the event `{event}`, and is not loaded: {why}");
        assert_eq!((unfit.to_string(), unfit.help()), (text, help.to_owned()));

        let settled = wrong(event, used, Need::Optional);
        assert_eq!(without(&settled), [] as [&str; 0]);
        let unfit = settled.unfit.first().unwrap();
        let text =
            format!("the plugin `acme/b` can use the event `{event}`, and runs without it: {why}");
        assert_eq!((unfit.to_string(), unfit.help()), (text, help.to_owned()));
    }
}

#[test]
fn who_needs_one_that_is_not_loaded_is_not_loaded_either_and_circles_stay() {
    use Need::{Optional, Required};
    let chain = [
        plugin("acme/a", &[("acme/gone:x", Required)]),
        plugin("acme/b", &[("acme/a:x", Required)]),
        plugin("acme/c", &[("acme/b:x", Optional), ("acme/a:x", Optional)]),
        plugin("acme/d", &[("acme/c:x", Required)]),
    ];
    let settled = settle(&chain);
    assert_eq!(without(&settled), ["acme/a", "acme/b"]);
    let unfit = settled.unfit.iter();
    let unfit: Vec<_> = unfit
        .map(|one| (one.subscriber.to_string(), one.event.to_string()))
        .collect();
    let told = [
        ("acme/a", "acme/gone:x"),
        ("acme/b", "acme/a:x"),
        ("acme/c", "acme/a:x"),
        ("acme/c", "acme/b:x"),
    ];
    assert_eq!(
        unfit,
        told.map(|(one, two)| (one.to_owned(), two.to_owned()))
    );

    let circle = [
        plugin("acme/a", &[("acme/b:x", Required)]),
        plugin("acme/b", &[("acme/a:x", Required)]),
    ];
    assert_eq!(settle(&circle), Settled::default());
}

#[test]
fn a_theme_sends_nothing() {
    let theme = manifest("acme/look", ExtensionKind::Theme);
    let listener = plugin("acme/a", &[("acme/look:x", Need::Required)]);
    let settled = settle([&theme, &listener]);
    let why: Vec<_> = settled.unfit.into_iter().flat_map(|one| one.why).collect();
    assert_eq!(why, [Mismatch::NoEmitter]);
}

/// Every site of four plugins, each of which may need one of the others or one that is not there:
/// whatever their order, the same are loaded, and these are all that can be loaded together.
#[test]
fn the_order_of_the_plugins_changes_nothing() {
    let ids = ["acme/a", "acme/b", "acme/c", "acme/d", "acme/gone"];
    for number in 0..5_usize.pow(4) {
        let wants: Vec<_> = (0..4_u32).map(|at| number / 5_usize.pow(at) % 5).collect();
        let site: Vec<_> = wants
            .iter()
            .zip(ids)
            .enumerate()
            .map(|(at, (wanted, id))| {
                let event = format!("{}:x", ids.get(*wanted).unwrap());
                let listens = [(event.as_str(), Need::Required)];
                // Nobody can listen to itself, so one that would needs nobody.
                plugin(id, if *wanted == at { &[] } else { &listens })
            })
            .collect();
        let settled = settle(&site);
        assert_eq!(settle(site.iter().rev()), settled);
        let turned = site.iter().skip(2).chain(site.iter().take(2));
        assert_eq!(settle(turned), settled);
        // Following what each needs ends at one that is not there, or never.
        let lost = |start: usize| {
            let mut at = start;
            for _ in 0..4 {
                at = wants.get(at).copied().unwrap_or(4);
            }
            at == 4
        };
        let lost: Vec<_> = (0..4).filter(|at| lost(*at)).collect();
        let lost: Vec<_> = lost
            .iter()
            .map(|at| (*ids.get(*at).unwrap()).to_owned())
            .collect();
        assert_eq!(without(&settled), lost, "{wants:?}");
    }
}

#[test]
fn an_optional_event_that_does_not_fit_is_no_subscription() {
    let picky = Plugin {
        tables: "[listens.\"acme/shop:viewed\"]\nneed = \"optional\"\nvalues = { price = \"text\" }\n",
        ..counter("acme/picky")
    };
    let loaded = load(&[
        shop("acme/shop", &["system.started"]),
        counter("acme/count"),
        picky,
    ]);
    let event = PluginEventName::parse("acme/shop:viewed").unwrap();
    let found = subscriptions(&loaded);
    let told = found.subscribers(&event).iter();
    let told: Vec<_> = told.map(|one| one.extension.to_string()).collect();
    assert_eq!(told, ["acme/count"]);
    assert_eq!(loaded.loaded.len(), 3);
}

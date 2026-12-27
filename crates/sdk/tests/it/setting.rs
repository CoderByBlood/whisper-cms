//! Settings: what `setting!` declares, what reading one gives, and what the section says of them
//! (specs/029-extension-configuration contracts/sdk.md, contracts/host-interface.md).

use std::cell::Cell;
use std::hint::black_box;

use whispercms::__private::{DeclaredSetting, section, section_len};
use whispercms::{Host, Level, Recorder, Setting, SettingError, SettingValue, setting};

setting! {
    /// The currency
    /// of all prices.
    ///
    /// Not told.
    pub Currency = "currency": choice { values: ["EUR", "USD"], required: true }
}
setting! {
    /// How many days a customer has to pay.
    pub Days = "days": integer { min: -1, max: 90, default: 14 }
}
setting! { pub Note = "note": text }
setting! { pub Share = "share": decimal { default: 0.5, label: "Share" } }
setting! { pub Loud = "loud": boolean { default: false, } }
setting! { pub Tags = "tags": text { list: true, max_count: 3 } }
setting! { pub Sizes = "sizes": integer { list: true, default: [1, 2] } }
setting! { pub Since = "since": date }
setting! { pub Accent = "accent": color { default: "#336699" } }
setting! { pub Terms = "terms": address }
setting! { pub Logo = "logo": media { list: false } }
setting! { pub Footer = "footer": long_text { default: "a\nb" } }
// A line break as it is, which JSON does not have in a text: the build refuses it.
setting! { pub Broken = "broken": text { default: "a
b" } }
setting! {
    /// What sending costs.
    pub struct Rate = "rates": group { max_count: 50 } {
        /// Two letters, such as `AT`.
        pub country: text { max_length: 2, required: true },
        pub price: decimal { min: 0, default: 4.5 },
        pub r#type: choice { values: ["a"] },
        pub zones: integer { list: true },
    }
}
setting! {
    pub struct Link = "links": group { default: [{ "to": "/a" }, { "to": "/b", "new": true }] } {
        pub to: address { required: true },
        pub new: boolean { default: false },
    }
}
setting! {
    struct Plain = "plain": group { word: text }
}

whispercms::plugin! {
    settings: [Currency, Days, Note],
    settings: [Broken, Share, Loud, Tags, Sizes, Since, Accent, Terms, Logo, Footer, Rate, Link, Plain],
}

/// Gives one value, or a result, for every setting.
struct Giving(i32, &'static str, Cell<usize>);

impl Giving {
    fn value(value: &'static str) -> Self {
        Self(
            i32::try_from(value.len()).unwrap_or(-9),
            value,
            Cell::default(),
        )
    }
}

impl Host for Giving {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }

    fn read_setting(&self, _: &str, into: &mut [u8]) -> i32 {
        self.2.set(self.2.get() + 1);
        let length = into.len().min(self.1.len());
        let from = self.1.as_bytes().get(..length).unwrap_or_default();
        into.iter_mut().zip(from).for_each(|(to, byte)| *to = *byte);
        self.0
    }
}

/// A host made before there were settings.
struct Old;

impl Host for Old {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }
}

#[test]
fn each_type_is_read_as_its_own() {
    let text = || "a".to_owned();
    assert_eq!(Giving::value("\"a\"").setting(&Currency), Ok(text()));
    assert_eq!(Giving::value("\"a\"").setting(&Note), Ok(Some(text())));
    assert_eq!(Giving::value("7").setting(&Days), Ok(7));
    assert_eq!(Giving::value("7").setting(&Share), Ok(7.0));
    assert_eq!(Giving::value("7.25").setting(&Share), Ok(7.25));
    assert_eq!(Giving::value("true").setting(&Loud), Ok(true));
    assert_eq!(Giving::value("[1]").setting(&Sizes), Ok(vec![1]));
    assert_eq!(
        Giving::value("[\"a\",\"b\"]").setting(&Tags),
        Ok(Some(vec![text(), "b".to_owned()]))
    );
    let date = "\"2026-12-24T08:00:00Z\"";
    assert_eq!(
        Giving::value(date).setting(&Since),
        Ok(Some("2026-12-24T08:00:00Z".to_owned()))
    );
    assert_eq!(Giving::value("\"a\"").setting(&Accent), Ok(text()));
    assert_eq!(Giving::value("\"a\"").setting(&Terms), Ok(Some(text())));
    assert_eq!(Giving::value("\"a\"").setting(&Logo), Ok(Some(text())));
    assert_eq!(Giving::value("\"a\"").setting(&Footer), Ok(text()));
    let rates = "[{\"country\":\"AT\",\"price\":6.9,\"type\":\"a\",\"zones\":[1]},\
                 {\"country\":\"DE\",\"price\":4.5}]";
    let austria = Rate {
        country: "AT".to_owned(),
        price: 6.9,
        r#type: Some("a".to_owned()),
        zones: Some(vec![1]),
    };
    let germany = Rate {
        country: "DE".to_owned(),
        price: 4.5,
        ..Rate::default()
    };
    assert_eq!(
        Giving::value(rates).setting(&Rate),
        Ok(Some(vec![austria, germany]))
    );
    let plain = Giving::value("[{}]").setting(&Plain);
    assert_eq!(plain, Ok(Some(vec![Plain { word: None }])));
}

#[test]
fn each_result_of_reading_is_typed() {
    let result = |code| Giving(code, "", Cell::default());
    assert_eq!(result(-3).setting(&Note), Ok(None));
    assert_eq!(result(-3).setting(&Days), Err(SettingError::Unreadable));
    assert_eq!(result(-2).setting(&Note), Err(SettingError::Denied));
    for code in [-1, -4, -9, 0] {
        let read = result(code).setting(&Note);
        assert_eq!(read, Err(SettingError::Unreadable), "{code}");
    }
    assert_eq!(Old.setting(&Note), Err(SettingError::Denied));
    let unreadable = |value| Giving::value(value).setting(&Rate).err();
    for value in ["7", "[7]", "[{}]", "[{\"country\":7}]", "[", "null"] {
        assert_eq!(unreadable(value), Some(SettingError::Unreadable), "{value}");
    }
    let entry = |fields: &str| {
        let read = serde_json::from_str(&format!("{{\"country\":\"AT\",{fields}}}")).unwrap();
        <Rate as SettingValue>::read(Some(&read))
    };
    assert!(entry("\"price\":1.5").is_some());
    for fields in [
        "\"price\":\"1\"",
        "\"price\":1.5,\"type\":7",
        "\"price\":1.5,\"zones\":7",
    ] {
        assert_eq!(entry(fields), None, "{fields}");
    }
    assert_eq!(<Rate as SettingValue>::read(None), None);
    // Lists that always have a value.
    for host in [result(-3), Giving::value("7")] {
        assert_eq!(host.setting(&Sizes), Err(SettingError::Unreadable));
        assert_eq!(host.setting(&Link), Err(SettingError::Unreadable));
    }
    let days = Giving::value("7.5").setting(&Days);
    assert_eq!(days, Err(SettingError::Unreadable));
    let shown = [SettingError::Denied, SettingError::Unreadable].map(|error| error.to_string());
    assert_eq!(
        shown,
        [
            "the site does not grant `read-settings`",
            "the host does not know this setting as it is declared"
        ]
    );
}

#[test]
fn a_long_value_is_read_a_second_time() {
    const LONG: [u8; 5_002] = {
        let mut text = [b'a'; 5_002];
        text[0] = b'"';
        text[5_001] = b'"';
        text
    };
    let host = Giving::value(std::str::from_utf8(&LONG).unwrap());
    let read = host.setting(&Note).ok().flatten().map(|note| note.len());
    assert_eq!((read, host.2.get()), (Some(5_000), 2));
    let host = Giving::value("\"a\"");
    assert!(host.setting(&Note).is_ok());
    assert_eq!(host.2.get(), 1);
}

#[test]
fn a_recorder_gives_defaults_and_what_it_is_told() {
    let host = Recorder::new();
    assert_eq!(host.setting(&Days), Ok(14));
    assert_eq!(host.setting(&Note), Ok(None));
    assert_eq!(host.setting(&Sizes), Ok(vec![1, 2]));
    assert_eq!(host.setting(&Footer), Ok("a\nb".to_owned()));
    assert_eq!(host.setting(&Broken), Err(SettingError::Unreadable));
    // One that a site must give.
    assert_eq!(host.setting(&Currency), Err(SettingError::Unreadable));
    let link = |to: &str, new| Link {
        to: to.to_owned(),
        new,
    };
    // Those of fields fill the entries of the default.
    assert_eq!(
        host.setting(&Link),
        Ok(vec![link("/a", false), link("/b", true)])
    );
    let rate = Rate {
        country: "AT".to_owned(),
        zones: Some(vec![3]),
        ..Rate::default()
    };
    let host = host
        .with_setting(&Days, 30)
        .with_setting(&Note, "a".to_owned())
        .with_setting(&Currency, "EUR")
        .with_setting(&Rate, vec![rate.clone()]);
    assert_eq!(host.setting(&Days), Ok(30));
    assert_eq!(host.setting(&Note), Ok(Some("a".to_owned())));
    assert_eq!(host.setting(&Currency), Ok("EUR".to_owned()));
    assert_eq!(host.setting(&Rate), Ok(Some(vec![rate])));
    // What was given can be taken back.
    let host = host.with_setting(&Note, None);
    assert_eq!(host.setting(&Note), Ok(None));
    assert_eq!(host.read_setting("note", &mut []), -3);
    let host = host.denying_settings();
    assert_eq!(host.setting(&Days), Err(SettingError::Denied));
    assert_eq!(host.read_setting("days", &mut []), -2);
}

#[test]
fn the_section_has_what_the_manifest_says_of_settings() {
    const ALL: &[DeclaredSetting] = &[
        Currency::DECLARED,
        Days::DECLARED,
        Note::DECLARED,
        Footer::DECLARED,
        Broken::DECLARED,
        Rate::DECLARED,
        Link::DECLARED,
    ];
    const LENGTH: usize = section_len(&["start"], &[], &[], &[], ALL);
    let written = section::<LENGTH>(&["start"], &[], &[], &[], black_box(ALL));
    assert_eq!(section_len(&[], &[], &[], &[], black_box(ALL)), LENGTH);
    assert_eq!(
        String::from_utf8_lossy(&written),
        "host-interface=^0.3\n\
         setting currency\nabout  The currency\nabout  of all prices.\nabout \nabout  Not told.\n\
         is {\"type\":\"choice\",\"values\":[\"EUR\", \"USD\"],\"required\":true}\n\
         setting days\nabout  How many days a customer has to pay.\n\
         is {\"type\":\"integer\",\"min\":-1,\"max\":90,\"default\":14}\n\
         setting note\nis {\"type\":\"text\"}\n\
         setting footer\nis {\"type\":\"long_text\",\"default\":\"a\\nb\"}\n\
         setting broken\nis {\"type\":\"text\",\"default\":\"a\tb\"}\n\
         setting rates\nabout  What sending costs.\nis {\"type\":\"group\",\"max_count\":50}\n\
         field country\nabout  Two letters, such as `AT`.\n\
         is {\"type\":\"text\",\"max_length\":2,\"required\":true}\n\
         field price\nis {\"type\":\"decimal\",\"min\":0,\"default\":4.5}\n\
         field type\nis {\"type\":\"choice\",\"values\":[\"a\"]}\n\
         field zones\nis {\"type\":\"integer\",\"list\":true}\n\
         setting links\n\
         is {\"type\":\"group\",\"default\":[{ \"to\": \"/a\" }, { \"to\": \"/b\", \"new\": true }]}\n\
         field to\nis {\"type\":\"address\",\"required\":true}\n\
         field new\nis {\"type\":\"boolean\",\"default\":false}\n"
    );
    assert_eq!(<Rate as Setting>::NAME, "rates");
}

#[test]
fn a_themes_section_has_them_after_its_routes() {
    const ROUTES: &[(&str, &str)] = &[("post", "")];
    const ALL: &[DeclaredSetting] = &[Note::DECLARED];
    const LENGTH: usize = whispercms::theme::section_len(&[], ROUTES, ALL);
    let written = whispercms::theme::section::<LENGTH>(&[], ROUTES, black_box(ALL));
    assert_eq!(
        String::from_utf8_lossy(&written),
        "host-interface=^0.3.1\nkind=theme\nGET post\nsetting note\nis {\"type\":\"text\"}\n"
    );
}

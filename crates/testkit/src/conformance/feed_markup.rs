//! The conformance suite of the `FeedMarkup` port.

mod insertions;

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedRule, FeedRules, Given};
use domain::configuration::BaseAddress;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::feed::{FeedFormat, FeedLimits, FeedOf, Identity};
use domain::html::PermittedHtml;

use super::verdict;
use crate::random_answers::below;

/// A feed of each format in which every rule can be broken by one change. `ID0` is the identity of the
/// feed, and `ID1` and `ID2` those of its entries.
const RSS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:content="http://purl.org/rss/1.0/modules/content/" xmlns:x="https://x.example/">
<channel>
<title>A &amp; B</title>
<link>https://example.com/</link>
<description>News</description>
<atom:link rel="self" href="https://example.com/feed/"/>
<lastBuildDate>Sun, 20 Dec 2026 08:00:00 +0000</lastBuildDate>
<!-- first -->
<item>
<title>One</title>
<link>https://example.com/one/</link>
<guid isPermaLink="false">ID1</guid>
<pubDate>Sun, 20 Dec 2026 08:00:00 +0000</pubDate>
<description>&lt;p&gt;One&lt;/p&gt;</description>
<content:encoded><![CDATA[<p>Whole <a href="https://example.com/">one</a></p>]]></content:encoded>
<enclosure url="https://example.com/a.mp3" length="1" type="audio/mpeg"/>
<x:own anything="/a/">/a/</x:own>
</item>
<item>
<guid isPermaLink="false">ID2</guid>
<description>Two</description>
</item>
</channel>
</rss>
"#;

const ATOM: &str = r#"<?xml version='1.0'?>
<feed xmlns="http://www.w3.org/2005/Atom">
<title>A</title>
<id>ID0</id>
<updated>2026-12-20T08:00:00Z</updated>
<link rel="self" href="https://example.com/feed/atom/"/>
<author><name>Ada</name></author>
<entry>
<title type="html">One</title>
<id>ID1</id>
<updated>2026-12-20T08:00:00Z</updated>
<published>2026-12-20T08:00:00+01:00</published>
<summary type="text">a &lt;b&gt;</summary>
<content type="html">&lt;p&gt;One&lt;/p&gt;</content>
</entry>
<entry>
<title>Two</title>
<id>
  ID2
</id>
<updated>2026-12-20T08:00:00Z</updated>
<author><name>Bo</name><uri>https://example.com/bo/</uri></author>
<content type="audio/mpeg" src="https://example.com/a.mp3"/>
</entry>
</feed>
"#;

/// One change of a feed, what it replaces, and the rule that it breaks with the line and column.
type Broken = (&'static str, &'static str, FeedRule, u32, u32);

const BROKEN_RSS: &[Broken] = &[
    ("version=\"2.0\"", "version=\"0.91\"", FeedRule::Root, 2, 1),
    ("<title>A &amp; B</title>", "", FeedRule::One("title"), 3, 1),
    (
        "<link>https://example.com/</link>",
        "",
        FeedRule::One("link"),
        3,
        1,
    ),
    (
        "<description>News</description>",
        "",
        FeedRule::One("description"),
        3,
        1,
    ),
    (
        "<description>News</description>",
        "<description>a</description><description>b</description>",
        FeedRule::One("description"),
        3,
        1,
    ),
    (
        "<title>One</title>",
        "<title>a</title><title>b</title>",
        FeedRule::One("title"),
        10,
        1,
    ),
    (
        "<description>Two</description>",
        "<description>a</description><description>b</description>",
        FeedRule::One("description"),
        20,
        1,
    ),
    (
        "<description>Two</description>",
        "",
        FeedRule::Titled,
        20,
        1,
    ),
    (
        "<guid isPermaLink=\"false\">ID2</guid>",
        "",
        FeedRule::One("guid"),
        20,
        1,
    ),
    (
        "<guid isPermaLink=\"false\">ID2",
        "<guid>ID2",
        FeedRule::Identity,
        21,
        1,
    ),
    (">ID2<", ">ID1<", FeedRule::Identity, 21, 1),
    (
        ">ID2<",
        ">https://example.com/two/<",
        FeedRule::Identity,
        21,
        1,
    ),
    (
        "Sun, 20 Dec 2026 08:00:00 +0000</pub",
        "2026-12-20T08:00:00Z</pub",
        FeedRule::Date,
        14,
        1,
    ),
    (
        "Sun, 20 Dec 2026 08:00:00 +0000</last",
        "today</last",
        FeedRule::Date,
        8,
        1,
    ),
    (
        "<link>https://example.com/one/</link>",
        "<link><b/></link>",
        FeedRule::Text,
        12,
        1,
    ),
    (
        "https://example.com/one/",
        "/one/",
        FeedRule::Address,
        12,
        1,
    ),
    (
        "https://example.com/a.mp3",
        "/a.mp3",
        FeedRule::Address,
        17,
        1,
    ),
    (
        "href=\"https://example.com/feed/\"",
        "href=\"/feed/\"",
        FeedRule::Address,
        7,
        1,
    ),
    (
        "&lt;p&gt;One&lt;/p&gt;",
        "<b>One</b>",
        FeedRule::Text,
        15,
        1,
    ),
    (
        "&lt;p&gt;One&lt;/p&gt;",
        "&lt;script&gt;a&lt;/script&gt;",
        FeedRule::Text,
        15,
        1,
    ),
    (
        "&lt;p&gt;One&lt;/p&gt;",
        "&lt;a href=&quot;/a/&quot;&gt;a&lt;/a&gt;",
        FeedRule::Text,
        15,
        1,
    ),
    ("<p>Whole", "<p onclick=\"a\">Whole", FeedRule::Text, 16, 1),
    ("<x:own", "é<script/><x:own", FeedRule::Foreign, 18, 2),
    ("<x:own", "<x:script/><x:own", FeedRule::Foreign, 18, 1),
    (
        "<x:own",
        "<b xmlns=\"http://www.w3.org/1999/xhtml\"/><x:own",
        FeedRule::Foreign,
        18,
        1,
    ),
    (
        "<x:own",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/><x:own",
        FeedRule::Foreign,
        18,
        1,
    ),
    (
        "<x:own",
        "<m:mi xmlns:m=\"http://www.w3.org/1998/Math/MathML\"/><x:own",
        FeedRule::Foreign,
        18,
        1,
    ),
    (
        "<x:own anything=\"/a/\">/a/",
        "<x:own><item/>",
        FeedRule::Place,
        18,
        8,
    ),
    ("</channel>", "</channel><item/>", FeedRule::Place, 24, 11),
];

const BROKEN_ATOM: &[Broken] = &[
    (
        "http://www.w3.org/2005/Atom",
        "https://atom.example/",
        FeedRule::Root,
        2,
        1,
    ),
    ("<title>A</title>", "", FeedRule::One("title"), 2, 1),
    ("<id>ID0</id>", "", FeedRule::One("id"), 2, 1),
    ("ID0", "ID1", FeedRule::Identity, 4, 1),
    ("ID0", "<b/>ID0", FeedRule::Identity, 4, 1),
    (
        "<updated>2026-12-20T08:00:00Z</updated>\n<link",
        "<link",
        FeedRule::One("updated"),
        2,
        1,
    ),
    ("<title>Two</title>", "", FeedRule::One("title"), 16, 1),
    ("<id>\n  ID2\n</id>", "", FeedRule::One("id"), 16, 1),
    (
        "<updated>2026-12-20T08:00:00Z</updated>\n<author>",
        "<author>",
        FeedRule::One("updated"),
        16,
        1,
    ),
    ("ID2", "ID0", FeedRule::Identity, 18, 1),
    (
        "<author><name>Ada</name></author>",
        "",
        FeedRule::Author,
        8,
        1,
    ),
    ("<name>Ada</name>", "", FeedRule::One("name"), 7, 1),
    (
        "2026-12-20T08:00:00+01:00",
        "2026-12-20",
        FeedRule::Date,
        12,
        1,
    ),
    ("https://example.com/bo/", "bo", FeedRule::Address, 22, 24),
    ("type=\"text\"", "type=\"xhtml\"", FeedRule::Text, 13, 1),
    (
        "src=\"https://example.com/a.mp3\"",
        "",
        FeedRule::Text,
        23,
        1,
    ),
    (
        "&lt;p&gt;One&lt;/p&gt;",
        "&lt;p style=\"position:fixed\"&gt;a",
        FeedRule::Text,
        14,
        1,
    ),
    (
        "&lt;p&gt;One&lt;/p&gt;",
        "&lt;iframe&gt;",
        FeedRule::Text,
        14,
        1,
    ),
];

/// Documents that are not well formed, or that say what a feed must not say.
const REFUSED: &[(&str, FeedRule)] = &[
    ("", FeedRule::Xml),
    ("a", FeedRule::Xml),
    ("<a>", FeedRule::Xml),
    ("<a></b>", FeedRule::Xml),
    ("<a/><b/>", FeedRule::Xml),
    ("<a/>b", FeedRule::Xml),
    ("<a b='1' b='2'/>", FeedRule::Xml),
    ("<a b=1/>", FeedRule::Xml),
    ("<a b/>", FeedRule::Xml),
    ("<a b='<'/>", FeedRule::Xml),
    ("<a b='1'c='2'/>", FeedRule::Xml),
    ("<a>&nbsp;</a>", FeedRule::Xml),
    ("<a>&</a>", FeedRule::Xml),
    ("<a>&#0;</a>", FeedRule::Xml),
    ("<a>&#+65;</a>", FeedRule::Xml),
    ("<a>&#x;</a>", FeedRule::Xml),
    ("<a><?b </a>", FeedRule::Xml),
    ("</a>", FeedRule::Xml),
    ("<a>&#xFFFF;</a>", FeedRule::Xml),
    ("<a>\u{1}</a>", FeedRule::Xml),
    ("<a>]]></a>", FeedRule::Xml),
    ("<1/>", FeedRule::Xml),
    ("<b:a/>", FeedRule::Xml),
    ("<:a/>", FeedRule::Xml),
    ("<a: xmlns:a='x'/>", FeedRule::Xml),
    ("<a :b='1'/>", FeedRule::Xml),
    ("<a xmlns:b='x' b:='1'/>", FeedRule::Xml),
    ("<a xmlns:b='x' b:1='1'/>", FeedRule::Xml),
    ("<a xmlns:b='x' b:c:d='1'/>", FeedRule::Xml),
    ("<a b:c='1'/>", FeedRule::Xml),
    (
        "<a xmlns:b='x' xmlns:c='x' b:d='1' c:d='2'/>",
        FeedRule::Xml,
    ),
    ("<a><!-- -- --></a>", FeedRule::Xml),
    ("<a><!-- </a>", FeedRule::Xml),
    ("<a><![CDATA[ </a>", FeedRule::Xml),
    (" <?xml version='1.0'?><a/>", FeedRule::Xml),
    ("<?xml versioncoding='utf-8'?><a/>", FeedRule::Xml),
    ("<?xml encoding='utf-8'?><a/>", FeedRule::Xml),
    ("<?xml version='1.1'?><a/>", FeedRule::Xml),
    ("<?xml version=1.0?><a/>", FeedRule::Xml),
    ("<?xml version?><a/>", FeedRule::Xml),
    ("<?xml version='1.0?><a/>", FeedRule::Xml),
    ("<?xml version='1.0'encoding='utf-8'?><a/>", FeedRule::Xml),
    (
        "<?xml version='1.0' standalone='maybe'?><a/>",
        FeedRule::Xml,
    ),
    ("<?xml version='1.0' version='1.0'?><a/>", FeedRule::Xml),
    ("<?xml version?><a/>", FeedRule::Xml),
    ("<?xml version=?><a/>", FeedRule::Xml),
    ("<?xml version='1.0'", FeedRule::Xml),
    (
        "<?xml version='1.0' standalone='yes' ?><a/>",
        FeedRule::Root,
    ),
    (
        "<?xml version='1.0'?><!DOCTYPE a><a/>",
        FeedRule::Declaration,
    ),
    (
        "<!DOCTYPE a [<!ENTITY b 'c'><!ENTITY d '&b;&b;'>]><a>&d;</a>",
        FeedRule::Declaration,
    ),
    (
        "<?xml version='1.0' encoding='UTF-16'?><a/>",
        FeedRule::Declaration,
    ),
    (
        "<?xml version='1.0' encoding=\"latin1\"?><a/>",
        FeedRule::Declaration,
    ),
    (
        "<?xml version='1.0'\tencoding\n= 'UTF-16'?><a/>",
        FeedRule::Declaration,
    ),
    ("<?xml-stylesheet href='a.xsl'?><a/>", FeedRule::Declaration),
    ("<a><?php a ?></a>", FeedRule::Declaration),
    ("<a/>", FeedRule::Root),
    ("<rss version='2.0'/>", FeedRule::One("channel")),
];

/// What was given for the feeds of this suite.
struct Setting {
    given: Given,
    permitted: PermittedHtml,
    entries: [Identity; 2],
}

/// The feeds of the site `https://example.com/`.
#[expect(clippy::unwrap_used, reason = "the address and the paths are valid")]
fn setting() -> Setting {
    let site = BaseAddress::parse("https://example.com/").unwrap();
    let entries = ["one", "two"].map(|slug| {
        let item = ContentId::new(ContentKind::Post, ContentPath::new(slug).unwrap());
        Identity::of_item(&site, &item)
    });
    let mut given = Given::new(Identity::of_feed(&site, &FeedOf::Posts));
    for entry in &entries {
        given.give_entry(entry.clone());
    }
    Setting {
        given,
        permitted: PermittedHtml::built_in(),
        entries,
    }
}

impl Setting {
    /// `text` with the identities in their places.
    fn written(&self, text: &str) -> String {
        let [one, two] = &self.entries;
        text.replace("ID0", self.given.feed().as_str())
            .replace("ID1", one.as_str())
            .replace("ID2", two.as_str())
    }

    fn check<F: FeedMarkup>(
        &self,
        markup: &F,
        text: &str,
        format: FeedFormat,
    ) -> Result<CheckedFeed, FeedFault> {
        let rules = FeedRules {
            format,
            given: &self.given,
            permitted: &self.permitted,
        };
        markup.check(self.written(text), &rules)
    }

    /// Whether `text` passes as it is, with the entries in their order.
    fn passes<F: FeedMarkup>(&self, markup: &F, text: &str, format: FeedFormat) -> bool {
        self.check(markup, text, format)
            .is_ok_and(|feed| feed.as_str() == self.written(text) && feed.entries() == self.entries)
    }

    /// What `text` with `old` replaced once gives, as a message when it is not the rule and the place.
    fn breaks<F: FeedMarkup>(
        &self,
        markup: &F,
        (text, format): (&str, FeedFormat),
        (old, new, rule, line, column): Broken,
    ) -> (bool, String) {
        let changed = text.replacen(old, new, 1);
        let gave = self.check(markup, &changed, format).err();
        let wanted = FeedFault { rule, line, column };
        (
            changed != text && gave == Some(wanted),
            format!("{old} → {new}: wanted {wanted}, gave {gave:?}"),
        )
    }
}

/// `text` with up to four characters or parts of feeds put in or taken out, by `state`.
fn damaged(text: &str, state: &mut u64) -> String {
    const PARTS: [&str; 16] = [
        "<",
        ">",
        "\"",
        "'",
        "&",
        "&lt;",
        "]]>",
        "<![CDATA[",
        "<!--",
        "-->",
        "<item>",
        "</entry>",
        "<b/>",
        "\u{0}",
        "é",
        "xmlns=''",
    ];
    let mut characters: Vec<char> = text.chars().collect();
    for _ in 0..=below(state, 4) {
        let at = below(state, characters.len());
        let removed = below(state, 3) * below(state, 8);
        let part = PARTS.get(below(state, 2 * PARTS.len())).unwrap_or(&"");
        let end = characters.len().min(at + removed);
        characters.splice(at..end, part.chars());
    }
    characters.into_iter().collect()
}

/// Checks the port's contract for finished feeds: every rule of
/// `specs/031-feeds/contracts/host-interface.md`, *What is checked*.
///
/// # Errors
///
/// The rules that do not hold, with what they gave.
pub fn check<F: FeedMarkup>(markup: &F) -> Result<(), String> {
    let setting = setting();
    let feeds = [(RSS, FeedFormat::Rss), (ATOM, FeedFormat::Atom)];
    let mut checks: Vec<(bool, String)> = Vec::new();
    for (text, format) in feeds {
        checks.push((
            setting.passes(markup, text, format),
            format!(
                "a correct {format} feed: gave {:?}",
                setting.check(markup, text, format)
            ),
        ));
        let marked = format!("\u{feff}{text}");
        checks.push((
            setting.passes(markup, &marked, format),
            format!("a {format} feed with a byte order mark"),
        ));
        let lines = text.replace('\n', "\r\n");
        checks.push((
            setting.passes(markup, &lines, format),
            format!("a {format} feed with the line breaks of Windows"),
        ));
        for (refused, rule) in REFUSED {
            let gave = setting.check(markup, refused, FeedFormat::Rss).err();
            checks.push((
                gave.is_some_and(|fault| fault.rule == *rule),
                format!("{refused}: wanted {rule:?}, gave {gave:?}"),
            ));
        }
    }
    let other = setting.check(markup, RSS, FeedFormat::Atom).err();
    checks.push((
        other.is_some_and(|fault| fault.rule == FeedRule::Root),
        format!("a feed of the other format: gave {other:?}"),
    ));
    checks.extend(
        BROKEN_RSS
            .iter()
            .map(|broken| setting.breaks(markup, feeds[0], *broken)),
    );
    checks.extend(
        BROKEN_ATOM
            .iter()
            .map(|broken| setting.breaks(markup, feeds[1], *broken)),
    );
    checks.extend(texts(markup));
    checks.extend(sizes(markup, &setting));
    checks.extend(insertions::checks(markup, &setting));
    checks.push(random(markup, &setting));
    verdict(
        "feed markup",
        checks.iter().map(|(held, rule)| (*held, rule.as_str())),
    )
}

/// Texts that WhisperCMS gave are taken as they are.
fn texts<F: FeedMarkup>(markup: &F) -> Vec<(bool, String)> {
    let mut setting = setting();
    let given = "<video src=\"/a.mp4\">\u{1}\r\n</video>";
    let escaped = "&lt;video src=\"/a.mp4\"&gt;&#13;\n&lt;/video&gt;";
    let split = escaped.replacen("video", "vi<!-- a -->deo", 1);
    let feed = |text: &str| RSS.replacen("&lt;p&gt;One&lt;/p&gt;", text, 1);
    let refused = setting
        .check(markup, &feed(escaped), FeedFormat::Rss)
        .is_err();
    setting.given.give_text(&given.into());
    let passes = |text: &str| setting.passes(markup, &feed(text), FeedFormat::Rss);
    vec![
        (
            refused && passes(escaped) && passes(&format!("\n {escaped}\n")) && passes(&split),
            "a text that was given is taken as it is, without the characters that XML cannot hold, \
             and with spaces or a comment"
                .to_owned(),
        ),
        (
            !passes(&format!("{escaped}a")),
            "a text that was given and then changed is checked".to_owned(),
        ),
    ]
}

/// The greatest size, and elements inside each other.
fn sizes<F: FeedMarkup>(markup: &F, setting: &Setting) -> Vec<(bool, String)> {
    let length = setting.written(RSS).len();
    let filled = |size: usize| format!("{RSS}{}", " ".repeat(size - length));
    let deep = |count: usize| {
        let nested = format!("{}{}", "<x:a>".repeat(count), "</x:a>".repeat(count));
        RSS.replacen("<x:own", &format!("{nested}<x:own"), 1)
    };
    let large = setting
        .check(markup, &filled(FeedLimits::FEED + 1), FeedFormat::Rss)
        .err();
    vec![
        (
            setting.passes(markup, &filled(FeedLimits::FEED), FeedFormat::Rss),
            "a feed of the greatest size".to_owned(),
        ),
        (
            large.is_some_and(|fault| fault.rule == FeedRule::Size),
            format!("a larger feed: gave {large:?}"),
        ),
        (
            setting.passes(markup, &deep(100_000), FeedFormat::Rss),
            "100,000 elements inside each other".to_owned(),
        ),
    ]
}

/// Damaged feeds never make the implementation panic, and what passes is unchanged and has only the
/// identities that were given.
fn random<F: FeedMarkup>(markup: &F, setting: &Setting) -> (bool, String) {
    let mut state = 31;
    let wrong = (0..1_000).find_map(|round| {
        let (text, format) = if round % 2 == 0 {
            (RSS, FeedFormat::Rss)
        } else {
            (ATOM, FeedFormat::Atom)
        };
        let text = damaged(text, &mut state);
        let feed = setting.check(markup, &text, format).ok()?;
        let known = feed
            .entries()
            .iter()
            .all(|one| setting.entries.contains(one));
        (!known || feed.as_str() != setting.written(&text)).then_some(text)
    });
    (wrong.is_none(), format!("damaged feeds: {wrong:?}"))
}

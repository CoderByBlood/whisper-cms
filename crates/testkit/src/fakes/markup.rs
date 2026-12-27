//! The in-memory fake of the `ContentMarkup` port.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use application::configuration::Position;
use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::markup::{
    ContentMarkup, Excess, FoundLink, FoundPicture, FoundUse, LinkAnswer, MarkupReport,
    MarkupRules, Refused, RefusedHtml, Rendered, Source, UseFault, UseProblem, Used,
};
use application::media::PictureReader;
use application::proposals::{InsertionMarkup, PagePlaces};
use domain::component::{Component, ComponentTag, Found, Piece, ValueFault, ValueProblem};
use domain::configuration::TimeZoneName;
use domain::content::PatternName;
use domain::feed::FeedFormat;
use domain::html::{
    AddressUse, Anchor, AttributeName, ElementName, KeptUse, OutlineEntry, PermittedHtml,
};
use domain::media::{PictureSize, Shown};
use domain::setting::SettingType;
use domain::template::Value;

use super::{FakeFeedMarkup, FakeInsertionMarkup, FakePictureReader};

/// Reads a small part of Markdown, one thing on each line: `[text](address)`, `![text](address)`,
/// `# heading` (one to six `#`), an element as `<name attribute="value">text</name>`, and any other
/// text, which is a paragraph. A link can have an image as its text, `[![text](address)](address)`. `>` at the start of a line quotes it, and more than 100 of them are
/// over the limit on nesting.
///
/// A component or a pattern starts on a line of its own, `<acme-shop-notice kind="note">`, and ends on another, by
/// `/>`, or on the same line with text between. It has none of the bounds of what one body can show.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeMarkup;

/// One line of a body: an element with its attributes and text.
#[derive(Clone)]
struct Line {
    name: String,
    /// Whether its tag ends by `/>`.
    is_single: bool,
    attributes: Vec<(String, String)>,
    text: String,
    /// The image that is the text of a link.
    image: Option<Box<Line>>,
    /// Whether it is an image of Markdown, whose empty text says nothing.
    is_markdown: bool,
}

impl Line {
    fn new(name: &str, attributes: &[(&str, &str)], text: &str) -> Self {
        Self {
            name: name.to_owned(),
            is_single: false,
            attributes: attributes
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            text: text.to_owned(),
            image: None,
            is_markdown: false,
        }
    }

    /// The image `![text](address)`.
    fn image(line: &str) -> Option<Self> {
        let (text, address) = link(line.strip_prefix('!')?)?;
        let image = Self::new("img", &[("src", address), ("alt", text)], "");
        let is_markdown = true;
        Some(Self {
            is_markdown,
            ..image
        })
    }

    /// The link `[![text](address)](address)`.
    fn linked_image(line: &str) -> Option<Self> {
        let inside = line.strip_prefix('[')?.strip_suffix(')')?;
        let parts = inside.rsplit_once("](");
        let parts = parts.and_then(|(image, address)| Self::image(image).zip(Some(address)));
        parts.map(|(image, address)| Self {
            image: Some(Box::new(image)),
            ..Self::new("a", &[("href", address)], "")
        })
    }

    /// It, and the image in it.
    fn all(&self) -> impl Iterator<Item = &Self> {
        std::iter::once(self).chain(self.image.as_deref())
    }

    /// The value of the attribute `name`.
    fn value(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(own, _)| own == name);
        found.map(|(_, value)| value.as_str())
    }

    /// What it says that it shows, if it is an image that says something.
    fn alt(&self) -> Option<String> {
        let alt = self.value("alt")?;
        let is_said = !alt.trim().is_empty() || (alt.is_empty() && !self.is_markdown);
        is_said.then(|| alt.trim().to_owned())
    }

    /// The element written on `line`, without the `>` before it.
    fn read(line: &str) -> Self {
        element(line)
            .or_else(|| Self::image(line))
            .or_else(|| Self::linked_image(line))
            .or_else(|| {
                link(line).map(|(text, address)| Self::new("a", &[("href", address)], text))
            })
            .or_else(|| {
                let text = line.trim_start_matches('#');
                let level = line.len() - text.len();
                let text = text
                    .strip_prefix(' ')
                    .filter(|_| (1..=6).contains(&level))?;
                Some(Self::new(&format!("h{level}"), &[], text))
            })
            .unwrap_or_else(|| Self::new("p", &[], line))
    }

    /// The heading's level, if it is one.
    fn level(&self) -> Option<u8> {
        self.name.strip_prefix('h')?.parse().ok()
    }

    /// The element as HTML, without an image in it.
    fn html(&self) -> String {
        let attributes = self
            .attributes
            .iter()
            .fold(String::new(), |before, (name, value)| {
                format!("{before} {name}=\"{}\"", escaped(value))
            });
        let text = escaped(&self.text);
        let name = &self.name;
        if name == "img" {
            format!("<img{attributes}>\n")
        } else {
            format!("<{name}{attributes}>{text}</{name}>\n")
        }
    }
}

/// The text and address of `[text](address)`.
fn link(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix('[')?.strip_suffix(')')?.split_once("](")
}

/// The element `<name attribute="value">text</name>`, or one without text.
fn element(line: &str) -> Option<Line> {
    let (tag, rest) = line.strip_prefix('<')?.split_once('>')?;
    let (name, written) = tag.split_once(' ').unwrap_or((tag, ""));
    let attributes: Vec<(String, String)> = { written.trim_end_matches('/').trim_end() }
        .split("\" ")
        .filter_map(|attribute| attribute.split_once("=\""))
        .map(|(name, value)| (name.to_owned(), unescaped(value.trim_end_matches('"'))))
        .collect();
    let text = rest.strip_suffix(&format!("</{name}>")).unwrap_or(rest);
    Some(Line {
        name: name.to_owned(),
        is_single: written.ends_with('/'),
        attributes,
        text: unescaped(text),
        image: None,
        is_markdown: false,
    })
}

/// What is known of the picture `shown`, as attributes.
fn known(shown: Option<Shown>) -> Vec<(String, String)> {
    let known = shown.map(|shown| shown.attributes());
    let known = known.into_iter().flatten();
    known
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn unescaped(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The lines of `body`, each with its number, and whether one is quoted too deeply.
fn lines(body: &str) -> (Vec<(u32, Line)>, Option<Excess>) {
    let mut deepest = 0;
    let read = (1..)
        .zip(body.lines())
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, line)| {
            let text = line.trim_start_matches(['>', ' ']);
            let quotes = line
                .strip_suffix(text)
                .map_or(0, |start| start.matches('>').count());
            deepest = deepest.max(quotes);
            (number, Line::read(text))
        })
        .collect();
    (read, (deepest > 100).then_some(Excess::Nesting))
}

/// What makes pages also checks feeds, as [`FakeFeedMarkup`] does.
impl FeedMarkup for FakeMarkup {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        FakeFeedMarkup.check(text, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        FakeFeedMarkup.feed_places(feed, format)
    }
}

/// What an owner writes into a widget, as [`FakeInsertionMarkup`] does it.
impl InsertionMarkup for FakeMarkup {
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String> {
        FakeInsertionMarkup.snippet(html, permitted)
    }

    fn places(&self, page: &str) -> PagePlaces {
        FakeInsertionMarkup.places(page)
    }
}

/// What stands on one line, or a part of it.
enum Part {
    /// An element of HTML.
    Element(Line),
    /// The start of a component or a pattern, with its attributes.
    Start(Used, Vec<(String, String)>),
    /// The end of one.
    End(Used),
}

/// What the tag `name` with `attributes` uses, if it is no element.
fn used(name: &str, attributes: &[(String, String)]) -> Option<Used> {
    let named = || attributes.iter().find(|(name, _)| name == "name");
    if name == Used::PATTERN {
        let name = named().and_then(|(_, name)| PatternName::new(name).ok());
        return Some(Used::Pattern(name));
    }
    ComponentTag::parse(name).map(Used::Component)
}

/// The parts of `line`: a component with everything that is on the same line, or an element.
fn parts(line: Line) -> Vec<Part> {
    let (tag, is_end) = line
        .name
        .strip_prefix('/')
        .map_or((line.name.as_str(), false), |tag| (tag, true));
    let (tag, is_whole) = { tag.strip_suffix('/') }.map_or((tag, false), |tag| (tag, true));
    let Some(used) = used(tag, &line.attributes) else {
        return vec![Part::Element(line)];
    };
    if is_end {
        return vec![Part::End(used)];
    }
    let is_single = is_whole || line.is_single;
    let mut parts = vec![Part::Start(used.clone(), line.attributes)];
    if !line.text.is_empty() {
        parts.push(Part::Element(Line::new("p", &[], &line.text)));
    }
    if is_single || !line.text.is_empty() {
        parts.push(Part::End(used));
    }
    parts
}

/// The parts of `lines` by `rules`, each with its line.
fn read(lines: Vec<(u32, Line)>, rules: MarkupRules<'_>) -> Vec<(u32, Part)> {
    let parts = |line| match rules.components {
        Some(_) => parts(line),
        None => vec![Part::Element(line)],
    };
    { lines.into_iter() }
        .flat_map(|(number, line)| parts(line).into_iter().map(move |part| (number, part)))
        .collect()
}

/// Whether both have the same tag.
fn is_same(one: &Used, other: &Used) -> bool {
    one.to_string() == other.to_string()
}

impl ContentMarkup for FakeMarkup {
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport {
        let permitted = rules.html;
        let (lines, excess) = lines(body);
        let mut report = MarkupReport {
            excess,
            ..MarkupReport::default()
        };
        let read = read(lines, rules);
        let mut open: Vec<&Used> = Vec::new();
        let follows = read.iter().skip(1).map(Some).chain([None]);
        for ((number, part), next) in read.iter().zip(follows) {
            let position = Position::new(*number, 1);
            let line = match part {
                Part::Element(line) => line,
                Part::Start(used, values) => {
                    let values = values.iter().map(|(_, value)| value.as_str());
                    let is_text = |(line, part): &(u32, Part)| {
                        *line == number + 1 && matches!(part, Part::Element(_))
                    };
                    report.uses.push(FoundUse {
                        used: used.clone(),
                        position,
                        unformatted: next.is_some_and(is_text),
                        library: FoundUse::sources(values),
                    });
                    open.push(used);
                    continue;
                }
                Part::End(used) => {
                    if let Some(at) = open.iter().rposition(|one| is_same(one, used)) {
                        open.remove(at);
                    } else {
                        report.uses.push(FoundUse {
                            used: used.clone(),
                            position,
                            unformatted: false,
                            library: Vec::new(),
                        });
                    }
                    continue;
                }
            };
            let mut refuse = |what| report.refused.push(RefusedHtml { what, position });
            if !permitted.permits(&line.name) {
                refuse(Refused::Element(ElementName::known(&line.name)));
                continue;
            }
            for line in line.all() {
                for (name, value) in &line.attributes {
                    if !permitted.permits_attribute(&line.name, name, value) {
                        refuse(Refused::Attribute(AttributeName::known(name)));
                    } else if let Some(used) = PermittedHtml::address_use(name) {
                        report.links.push(FoundLink {
                            written: value.clone(),
                            used,
                            position,
                        });
                    }
                }
            }
            for image in line.all().filter(|line| line.name == "img") {
                let alt = image.alt();
                report.pictures.push(FoundPicture {
                    written: image.value("src").unwrap_or_default().to_owned(),
                    is_alone: line.image.is_some() && alt.as_ref().is_some_and(String::is_empty),
                    alt,
                    position,
                });
            }
        }
        report
    }

    fn render(
        &self,
        body: &str,
        rules: MarkupRules<'_>,
        source: impl Source,
    ) -> Result<Rendered, Excess> {
        let (lines, excess) = lines(body);
        if let Some(excess) = excess {
            return Err(excess);
        }
        let mut show = Show {
            rules,
            source,
            rendered: Rendered::default(),
            taken: BTreeSet::new(),
        };
        // A pattern that shows itself is within one that is shown here, which is left out.
        show.parts(&read(lines, rules), &[]).unwrap_or_default();
        Ok(show.rendered)
    }
}

/// A body as it is made to HTML.
struct Show<'a, S> {
    rules: MarkupRules<'a>,
    source: S,
    rendered: Rendered,
    taken: BTreeSet<Anchor>,
}

/// A component of a site, the site's time zone, and the values of one use.
type Fitting<'a> = (&'a Component, &'a TimeZoneName, BTreeMap<String, Value>);

/// The component `tag` by `rules` with its values as `attributes` give them, or what is wrong with this use of it.
fn fitting<'a>(
    rules: MarkupRules<'a>,
    tag: &ComponentTag,
    attributes: &[(String, String)],
    inside: &[(u32, Part)],
) -> Result<Fitting<'a>, Vec<UseFault>> {
    let found = { rules.components }.map(|(all, zone)| (all.find(tag), zone));
    let (component, zone) = match found {
        Some((Found::Component(_, component), zone)) => (component, zone),
        Some((Found::Taken(_), _)) => return Err(vec![UseFault::Taken]),
        Some((Found::Unknown(_), _)) => return Err(vec![UseFault::Unknown]),
        Some((Found::Missing, _)) | None => return Err(Vec::new()),
    };
    if !component.has_inside() && !inside.is_empty() {
        return Err(vec![UseFault::Inside]);
    }
    let read = component.read(attributes);
    read.map(|values| (component, zone, values))
        .map_err(|problems| problems.into_iter().map(UseFault::Value).collect())
}

/// The addresses among the `values` of `component`: the name of each, what is written, and what it is used for.
fn addresses(
    component: &Component,
    values: &BTreeMap<String, Value>,
) -> Vec<(String, String, AddressUse)> {
    let all = component.values().iter().filter_map(|value| {
        let used = match value.of() {
            SettingType::Address => Some(AddressUse::Link),
            SettingType::Media => Some(AddressUse::Load),
            _ => None,
        };
        let name = value.name().as_str();
        let written = values.get(name).and_then(Value::written);
        written
            .zip(used)
            .map(|(written, used)| (name.to_owned(), written.to_owned(), used))
    });
    all.collect()
}

/// Puts `answer` in the place of the address `name` among `values`.
fn settle(
    values: &mut BTreeMap<String, Value>,
    name: String,
    answer: LinkAnswer,
) -> Result<(), Vec<UseFault>> {
    match answer {
        LinkAnswer::Leads(to) => {
            values.insert(name, Value::Text(to.into()));
        }
        LinkAnswer::Nowhere => {
            values.remove(&name);
        }
        LinkAnswer::Refused(reason) => {
            let fault = ValueFault::Refused(reason);
            return Err(vec![UseFault::Value(ValueProblem { name, fault })]);
        }
    }
    Ok(())
}

impl<'a, S: Source> Show<'a, S> {
    /// Shows `parts`, which are within the patterns `around`. Fails with the way from a pattern among these to itself.
    fn parts(
        &mut self,
        mut parts: &[(u32, Part)],
        around: &[PatternName],
    ) -> Result<(), Vec<PatternName>> {
        while let Some(((number, part), rest)) = parts.split_first() {
            parts = rest;
            match part {
                Part::Element(line) => self.element(line, around.last()),
                Part::End(used) => self.wrong(used, *number, UseFault::Unopened, around),
                Part::Start(used, attributes) => {
                    let mut open = 1_usize;
                    let end = rest.iter().position(|(_, part)| {
                        match part {
                            Part::Start(other, _) if is_same(used, other) => open += 1,
                            Part::End(other) if is_same(used, other) => open -= 1,
                            _ => {}
                        }
                        open == 0
                    });
                    let Some((inside, after)) = end.and_then(|end| rest.split_at_checked(end))
                    else {
                        self.wrong(used, *number, UseFault::Unclosed, around);
                        continue;
                    };
                    parts = after.get(1..).unwrap_or_default();
                    let faults = match used {
                        Used::Pattern(name) => {
                            self.pattern(name.as_ref(), attributes, inside, around)?
                        }
                        Used::Component(tag) => self.component(tag, attributes, inside, around)?,
                    };
                    if let Err(faults) = faults {
                        for fault in faults {
                            self.wrong(used, *number, fault, around);
                        }
                        self.parts(inside, around)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Notes what is wrong with `used` on the line `number`, unless it is in a pattern.
    fn wrong(&mut self, used: &Used, number: u32, fault: UseFault, around: &[PatternName]) {
        if around.is_empty() {
            self.rendered.problems.push(UseProblem {
                used: used.clone(),
                position: Position::new(number, 1),
                fault,
            });
        }
    }

    /// Shows the pattern `name` within those `around` it, or says why not.
    fn pattern(
        &mut self,
        name: Option<&PatternName>,
        attributes: &[(String, String)],
        inside: &[(u32, Part)],
        around: &[PatternName],
    ) -> Result<Result<(), Vec<UseFault>>, Vec<PatternName>> {
        let unknown = attributes.iter().filter(|(name, _)| name != "name");
        let unknown = unknown.map(|(name, _)| {
            UseFault::Value(ValueProblem {
                name: name.clone(),
                fault: ValueFault::Unknown,
            })
        });
        let mut faults: Vec<_> = unknown.collect();
        faults.extend((!inside.is_empty()).then_some(UseFault::Inside));
        let body = name.and_then(|name| Some((name, self.source.pattern(name)?)));
        let Some((name, body)) = body else {
            faults.push(UseFault::NoPattern);
            return Ok(Err(faults));
        };
        if !faults.is_empty() {
            return Ok(Err(faults));
        }
        let way: Vec<_> = around.iter().chain([name]).cloned().collect();
        if let Some(at) = around.iter().position(|one| one == name) {
            return Err(way.into_iter().skip(at).collect());
        }
        let (lines, _) = lines(&body);
        let before = self.rendered.content.clone();
        match self.parts(&read(lines, self.rules), &way) {
            Err(way) if way.first() == Some(name) => {
                self.rendered.content = before;
                Ok(Err(vec![UseFault::Loop(way)]))
            }
            shown => shown.map(Ok),
        }
    }

    /// The component `tag` with its values, read from `attributes` within `document`; or what is wrong with this use
    /// of it, which is nothing for one that is missing.
    fn fits(
        &mut self,
        tag: &ComponentTag,
        attributes: &[(String, String)],
        inside: &[(u32, Part)],
        document: Option<&PatternName>,
    ) -> Result<Fitting<'a>, Vec<UseFault>> {
        let (component, zone, mut values) = fitting(self.rules, tag, attributes, inside)?;
        for (name, written, used) in addresses(component, &values) {
            let answer = self.source.address(document, &written, used);
            settle(&mut values, name, answer)?;
        }
        Ok((component, zone, values))
    }

    /// Shows the component `tag` with `attributes`, which has `inside` between its tags; or says why not, which is
    /// nothing for one that is missing.
    fn component(
        &mut self,
        tag: &ComponentTag,
        attributes: &[(String, String)],
        inside: &[(u32, Part)],
        around: &[PatternName],
    ) -> Result<Result<(), Vec<UseFault>>, Vec<PatternName>> {
        let fits = self.fits(tag, attributes, inside, around.last());
        let (component, zone, values) = match fits {
            Ok(fits) => fits,
            Err(faults) => return Ok(Err(faults)),
        };
        let place = self.rendered.content.uses.len();
        let start = self.rendered.content.html.len();
        let mut within = None;
        for piece in component.form().show(&values, zone) {
            let html = &mut self.rendered.content.html;
            match piece {
                Piece::Open(name, attributes) => html.push_str(&tag_of(name, &attributes)),
                Piece::Close(name) => html.extend(["</", name, ">"]),
                Piece::Text(text) => html.push_str(&escaped(&text)),
                Piece::Inside => {
                    let from = html.len();
                    self.parts(inside, around)?;
                    within = Some(from..self.rendered.content.html.len());
                }
            }
        }
        let content = &mut self.rendered.content;
        // Before those that are in it.
        let kept = KeptUse {
            tag: tag.clone(),
            values,
            whole: start..content.html.len(),
            inside: within,
        };
        content.uses.insert(place, kept);
        content.html.push('\n');
        Ok(Ok(()))
    }

    /// Shows an element of the body, or of the pattern `document`.
    fn element(&mut self, line: &Line, document: Option<&PatternName>) {
        let permitted = self.rules.html;
        if let Some(image) = &line.image {
            let before = self.rendered.content.html.len();
            self.element(image, document);
            let html = self.rendered.content.html.split_off(before);
            let address = line.value("href").unwrap_or_default();
            let html = match self.source.address(document, address, AddressUse::Link) {
                LinkAnswer::Leads(to) => format!("<a href=\"{}\">{html}</a>\n", escaped(&to)),
                LinkAnswer::Nowhere | LinkAnswer::Refused(_) => html,
            };
            self.rendered.content.html.push_str(&html);
            return;
        }
        let mut line = if permitted.permits(&line.name) {
            line.clone()
        } else {
            Line::new("p", &[], &line.text)
        };
        let name = line.name.clone();
        line.attributes
            .retain(|(attribute, value)| permitted.permits_attribute(&name, attribute, value));
        let mut led = line.attributes.clone();
        let mut asked = |written: &str, used| self.source.address(document, written, used);
        let leads = led.iter_mut().all(|(attribute, value)| {
            match PermittedHtml::address_use(attribute).map(|used| asked(value, used)) {
                Some(LinkAnswer::Nowhere | LinkAnswer::Refused(_)) => false,
                Some(LinkAnswer::Leads(address)) => {
                    *value = address;
                    true
                }
                None => true,
            }
        });
        if leads {
            if line.name == "img" && !Shown::is_given(led.iter().map(|(name, _)| name.as_str())) {
                let written = line.value("src").unwrap_or_default();
                led.extend(known(self.source.picture(document, written)));
            }
            line.attributes = led;
        } else {
            let alternative = line.attributes.iter().find(|(name, _)| name == "alt");
            let text = alternative.map_or(line.text.clone(), |(_, text)| text.clone());
            line = Line::new("p", &[], &text);
        }
        if let Some(level) = line.level() {
            let own = line.attributes.iter().find(|(name, _)| name == "id");
            let first = own.map_or_else(|| Anchor::of(&line.text), |(_, id)| Anchor::written(id));
            let anchor = std::iter::once(first.clone())
                .chain((1..=u32::MAX).map(|number| first.numbered(number)))
                .find(|anchor| !self.taken.contains(anchor))
                .unwrap_or(first);
            self.taken.insert(anchor.clone());
            line.attributes = vec![("id".to_owned(), anchor.to_string())];
            self.rendered.content.outline.push(OutlineEntry {
                level,
                text: line.text.clone(),
                anchor,
            });
        }
        self.rendered.content.html.push_str(&line.html());
    }
}

/// The start tag `name` with `attributes`.
fn tag_of(name: &str, attributes: &[(&str, Cow<'_, str>)]) -> String {
    let attributes = attributes
        .iter()
        .fold(String::new(), |before, (name, value)| {
            format!("{before} {name}=\"{}\"", escaped(value))
        });
    format!("<{name}{attributes}>")
}

/// Knows the pictures that [`FakePictureReader`] knows.
impl PictureReader for FakeMarkup {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        FakePictureReader.size(beginning)
    }
}

//! The `ContentMarkup` conformance suite: the fake passes it, and one that breaks each rule does
//! not.

use std::cell::Cell;

use application::configuration::Position;
use application::markup::{
    ContentMarkup, Excess, LinkAnswer, MarkupReport, MarkupRules, Rendered, Source,
};
use domain::content::PatternName;
use domain::html::{AddressUse, PermittedHtml};
use domain::media::Shown;
use testkit::conformance::markup;
use testkit::fakes::FakeMarkup;

/// The rule a [`Broken`] fake breaks.
#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Pure,
    Position,
    Asked,
    Answered,
    Permitted,
    Headings,
    Excess,
    Kept,
    Empty,
    Document,
    Found,
    Told,
    Place,
    Text,
    Mistake,
    Sign,
    Texts,
    Unmeasured,
    Guessed,
}

/// The fake, but for one rule.
struct Broken {
    rule: Rule,
    calls: Cell<u32>,
}

/// A source whose answers are changed for a rule, by the fake that breaks it.
struct Changed<S> {
    rule: Rule,
    source: S,
}

impl<S: Source> Source for Changed<S> {
    fn address(
        &mut self,
        document: Option<&PatternName>,
        written: &str,
        used: AddressUse,
    ) -> LinkAnswer {
        if self.rule == Rule::Asked {
            let _ = self.source.address(document, written, used);
        }
        let document = document.filter(|_| self.rule != Rule::Document);
        match (self.rule, self.source.address(document, written, used)) {
            (Rule::Answered, LinkAnswer::Nowhere) => LinkAnswer::Leads("/hidden/".into()),
            (_, answered) => answered,
        }
    }

    fn pattern(&mut self, name: &PatternName) -> Option<String> {
        self.source.pattern(name)
    }

    fn picture(&mut self, document: Option<&PatternName>, written: &str) -> Option<Shown> {
        let shown = self.source.picture(document, written);
        shown.filter(|_| self.rule != Rule::Unmeasured)
    }
}

impl ContentMarkup for Broken {
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport {
        let mut report = FakeMarkup.inspect(body, rules);
        match self.rule {
            Rule::Position => {
                let links = report.links.iter_mut();
                links.for_each(|link| link.position = Position::new(1, 1));
            }
            Rule::Excess => report.excess = None,
            Rule::Found => report.uses.truncate(1),
            Rule::Texts => report.pictures.retain(|picture| picture.alt.is_some()),
            _ => {}
        }
        report
    }

    fn render(
        &self,
        body: &str,
        rules: MarkupRules<'_>,
        source: impl Source,
    ) -> Result<Rendered, Excess> {
        self.calls.set(self.calls.get() + 1);
        let rule = self.rule;
        let mut rendered = FakeMarkup.render(body, rules, Changed { rule, source })?;
        let content = &mut rendered.content;
        match self.rule {
            Rule::Pure => {
                let calls = self.calls.get().to_string();
                content.html = content.html.clone() + "<p>" + &calls + "</p>\n";
            }
            Rule::Permitted => content.html.push_str("<button>press</button>"),
            Rule::Headings => content.outline.truncate(1),
            Rule::Kept => content.html = content.html.replace("<kbd", "<i"),
            Rule::Empty if body.is_empty() => content.html.push('\n'),
            Rule::Told => content.uses.truncate(1),
            Rule::Place => {
                let uses = content.uses.iter_mut();
                uses.for_each(|kept| kept.whole.end = kept.whole.start);
            }
            Rule::Text => content.html = content.html.replace("&lt;b", "<b "),
            Rule::Mistake => rendered.problems.clear(),
            Rule::Guessed => content.html = content.html.replace("alt=", "height=\"1\" alt="),
            Rule::Sign => content.html.push_str("<!-- other-shop -->"),
            _ => {}
        }
        Ok(rendered)
    }
}

#[test]
fn the_fake_honors_the_contract() {
    assert_eq!(markup::check(&FakeMarkup), Ok(()));
}

#[test]
fn each_broken_rule_is_named() {
    for (rule, part) in [
        (Rule::Pure, "the same arguments"),
        (Rule::Position, "at its place"),
        (Rule::Asked, "asked for once"),
        (Rule::Answered, "nowhere leave the text alone"),
        (Rule::Permitted, "only permitted HTML"),
        (Rule::Headings, "every heading"),
        (Rule::Excess, "over a limit"),
        (Rule::Kept, "must be kept"),
        (Rule::Empty, "an empty body"),
        (Rule::Document, "asked for as its own"),
        (Rule::Found, "every use must be found"),
        (Rule::Told, "each component that is shown must be told"),
        (Rule::Place, "which the result tells"),
        (Rule::Text, "a value must stay text"),
        (Rule::Mistake, "a mistake must be told"),
        (Rule::Sign, "a missing component no sign"),
        (Rule::Texts, "every picture must be found"),
        (Rule::Unmeasured, "what is known of a picture"),
        (Rule::Guessed, "must be as it is written"),
    ] {
        let broken = Broken {
            rule,
            calls: Cell::new(0),
        };
        let message = markup::check(&broken).expect_err(part);
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn the_fake_reads_its_lines() {
    let permitted = PermittedHtml::built_in();
    let body = ">> a < b\n####### x\n#x\n<h2 id=\"own\">A</h2>\n<h3 id=\"own\">B</h3>\n<odd>t</odd>\n\
                <p odd=\"1\">t</p>\n";
    let content = FakeMarkup.render(body, MarkupRules::html(&permitted), |_: &str, _| {
        LinkAnswer::Nowhere
    });
    let html = "<p>a &lt; b</p>\n<p>####### x</p>\n<p>#x</p>\n<h2 id=\"own\">A</h2>\n\
                <h3 id=\"own-1\">B</h3>\n<p>t</p>\n<p>t</p>\n";
    assert_eq!(
        content.map(|rendered| rendered.content.html),
        Ok(html.to_owned())
    );
    let report = FakeMarkup.inspect(body, MarkupRules::html(&permitted));
    assert_eq!(report.refused.len(), 2);
}

/// Links to `/gone` lead nowhere, and others to themselves below `/site`.
fn known(written: &str, _: AddressUse) -> LinkAnswer {
    if written == "/gone" {
        LinkAnswer::Nowhere
    } else {
        LinkAnswer::Leads(format!("/site{written}"))
    }
}

#[test]
fn the_fake_renders_each_kind_of_line() {
    let html = PermittedHtml::built_in();
    let body = "# Title\n# Title\n<h2 id=\"own\">Own</h2>\n[here](/a)\n[gone](/gone)\n\
                ![seen](/b.jpg)\n![lost](/gone)\n<script>x</script>\n<p title=\"t\">Text</p>\n\
                !a\n[b\n<c\n[![in](/a)](/b)\n[![in](/a)](/gone)\n";
    let rendered = FakeMarkup
        .render(body, MarkupRules::html(&html), known)
        .unwrap()
        .content;
    assert_eq!(
        rendered.html,
        "<h1 id=\"title\">Title</h1>\n<h1 id=\"title-1\">Title</h1>\n<h2 id=\"own\">Own</h2>\n\
         <a href=\"/site/a\">here</a>\n<p>gone</p>\n<img src=\"/site/b.jpg\" alt=\"seen\">\n\
         <p>lost</p>\n<p>x</p>\n<p title=\"t\">Text</p>\n\
         <p>!a</p>\n<p>[b</p>\n<p>&lt;c</p>\n<a href=\"/site/b\"><img src=\"/site/a\" alt=\"in\">\n</a>\n\
         <img src=\"/site/a\" alt=\"in\">\n"
    );
    assert_eq!(rendered.outline.len(), 3);
    let deep = format!("{} deep", ">".repeat(101));
    assert_eq!(
        FakeMarkup.render(&deep, MarkupRules::html(&html), known),
        Err(Excess::Nesting)
    );
}

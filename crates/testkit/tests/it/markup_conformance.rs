//! The `ContentMarkup` conformance suite: the fake passes it, and one that breaks each rule does
//! not.

use std::cell::Cell;

use application::configuration::Position;
use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupReport};
use domain::html::{AddressUse, PermittedHtml, RenderedContent};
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
}

/// The fake, but for one rule.
struct Broken {
    rule: Rule,
    calls: Cell<u32>,
}

impl ContentMarkup for Broken {
    fn inspect(&self, body: &str, permitted: &PermittedHtml) -> MarkupReport {
        let mut report = FakeMarkup.inspect(body, permitted);
        if self.rule == Rule::Position {
            report
                .links
                .iter_mut()
                .for_each(|link| link.position = Position::new(1, 1));
        }
        if self.rule == Rule::Excess {
            report.excess = None;
        }
        report
    }

    fn render(
        &self,
        body: &str,
        permitted: &PermittedHtml,
        mut answer: impl FnMut(&str, AddressUse) -> LinkAnswer,
    ) -> Result<RenderedContent, Excess> {
        self.calls.set(self.calls.get() + 1);
        let mut content = FakeMarkup.render(body, permitted, |written, used| {
            if self.rule == Rule::Asked {
                let _ = answer(written, used);
            }
            match (self.rule, answer(written, used)) {
                (Rule::Answered, LinkAnswer::Nowhere) => LinkAnswer::Leads("/hidden/".into()),
                (_, answered) => answered,
            }
        })?;
        match self.rule {
            Rule::Pure => {
                let calls = self.calls.get().to_string();
                content.html = content.html + "<p>" + &calls + "</p>\n";
            }
            Rule::Permitted => content.html.push_str("<button>press</button>"),
            Rule::Headings => content.outline.truncate(1),
            Rule::Kept => content.html = content.html.replace("<kbd", "<i"),
            Rule::Empty if body.is_empty() => content.html.push('\n'),
            _ => {}
        }
        Ok(content)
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
    let content = FakeMarkup.render(body, &permitted, |_, _| LinkAnswer::Nowhere);
    let html = "<p>a &lt; b</p>\n<p>####### x</p>\n<p>#x</p>\n<h2 id=\"own\">A</h2>\n\
                <h3 id=\"own-1\">B</h3>\n<p>t</p>\n<p>t</p>\n";
    assert_eq!(content.map(|content| content.html), Ok(html.to_owned()));
    let report = FakeMarkup.inspect(body, &permitted);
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
                !a\n[b\n<c\n";
    let rendered = FakeMarkup.render(body, &html, known).unwrap();
    assert_eq!(
        rendered.html,
        "<h1 id=\"title\">Title</h1>\n<h1 id=\"title-1\">Title</h1>\n<h2 id=\"own\">Own</h2>\n\
         <a href=\"/site/a\">here</a>\n<p>gone</p>\n<img src=\"/site/b.jpg\" alt=\"seen\">\n\
         <p>lost</p>\n<p>x</p>\n<p title=\"t\">Text</p>\n\
         <p>!a</p>\n<p>[b</p>\n<p>&lt;c</p>\n"
    );
    assert_eq!(rendered.outline.len(), 3);
    let deep = format!("{} deep", ">".repeat(101));
    assert_eq!(FakeMarkup.render(&deep, &html, known), Err(Excess::Nesting));
}

//! The tree of a page is the one that browsers make, by the standard's own examples of what is moved.

use testkit::tree::{Part, element, read};

/// `part` as HTML, with each attribute, and comments as `(text)`.
fn shown(part: &Part) -> String {
    let inner: String = part.parts().iter().map(shown).collect();
    match part {
        Part::Text(text) => text.clone(),
        Part::Comment(text) => format!("({text})"),
        Part::Element(name, attributes, _) => {
            let attributes = attributes.iter();
            let attributes: String = attributes.map(|(a, b)| [" ", a, "=", b].concat()).collect();
            format!("<{name}{attributes}>{inner}</{name}>")
        }
    }
}

/// The body that a browser makes of `html`.
fn body(html: &str) -> String {
    element(&read(html), "body").map_or_default(shown)
}

#[test]
fn what_a_table_cannot_hold_is_moved_before_it() {
    assert_eq!(
        body("a<table>b<tr><td>c</td>d<i>e</i></tr></table>f"),
        "<body>abd<i>e</i><table><tbody><tr><td>c</td></tr></tbody></table>f</body>"
    );
}

#[test]
fn elements_that_are_not_closed_in_order_are_made_anew() {
    assert_eq!(
        body("<p>1<b>2<i>3</b>4</i>5</p>"),
        "<body><p>1<b>2<i>3</i></b><i>4</i>5</p></body>"
    );
    assert_eq!(
        body("<b>1<p>2</b>3</p>"),
        "<body><b>1</b><p><b>2</b>3</p></body>"
    );
}

#[test]
fn a_second_body_adds_the_attributes_that_the_first_does_not_have() {
    assert_eq!(
        body("<body a=1>x<body a=2 b=3>y"),
        "<body a=1 b=3>xy</body>"
    );
}

#[test]
fn an_instruction_is_a_comment_and_what_a_template_holds_is_in_it() {
    assert_eq!(
        body("<!DOCTYPE html><body><?php a ?><template><p>b</template>"),
        "<body>(?php a ?)<template><p>b</p></template></body>"
    );
}

#[test]
fn comments_are_left_out_by_name_and_the_texts_beside_them_are_one() {
    let page = read("<p>a<!--x-->b<!--y-->c</p>");
    let kept = page.without(&|text| text == "x");
    assert_eq!(
        element(&kept, "p").map(shown),
        Some("<p>ab(y)c</p>".to_owned())
    );
}

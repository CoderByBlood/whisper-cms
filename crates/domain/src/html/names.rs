//! The names of elements and attributes a site may permit (specs/016-content-rendering research
//! R8).

use super::AddressUse;
use crate::configuration::InvalidValue;

/// The elements of HTML a site may permit, the built-in ones included, in order.
const ELEMENTS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "br",
    "button",
    "canvas",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "div",
    "dl",
    "dt",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "map",
    "mark",
    "menu",
    "meter",
    "nav",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "picture",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "search",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strike",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "track",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

/// The elements that can never be permitted, each with the reason.
const NEVER: &[(&str, &str)] = &[
    ("script", SCRIPT),
    ("object", PLUG_IN),
    ("embed", PLUG_IN),
    ("applet", PLUG_IN),
    ("param", PLUG_IN),
    ("base", HEAD),
    ("meta", HEAD),
    ("link", HEAD),
    ("title", HEAD),
    ("style", PAGE),
    ("head", PAGE),
    ("body", PAGE),
    ("html", PAGE),
    ("frame", PAGE),
    ("frameset", PAGE),
    ("noframes", RAW),
    ("noscript", RAW),
    ("noembed", RAW),
    ("template", RAW),
    ("xmp", RAW),
    ("plaintext", RAW),
];

const SCRIPT: &str = "can never be permitted: it runs script";
const PLUG_IN: &str = "can never be permitted: it loads a plug-in";
const HEAD: &str = "can never be permitted: it belongs in a page's head";
const PAGE: &str = "can never be permitted: it changes the whole page";
const RAW: &str = "can never be permitted: each browser reads its content differently";

/// The attributes that reports name: those people write most. Another one may be text of the
/// body, which reports never hold.
const KNOWN_ATTRIBUTES: &[&str] = &[
    "action",
    "align",
    "allow",
    "allowfullscreen",
    "alt",
    "autoplay",
    "background",
    "bgcolor",
    "border",
    "cellpadding",
    "cellspacing",
    "checked",
    "cite",
    "class",
    "color",
    "colspan",
    "contenteditable",
    "controls",
    "data",
    "datetime",
    "dir",
    "disabled",
    "download",
    "face",
    "for",
    "formaction",
    "frameborder",
    "height",
    "hidden",
    "href",
    "hreflang",
    "http-equiv",
    "id",
    "lang",
    "loading",
    "loop",
    "media",
    "method",
    "muted",
    "name",
    "onblur",
    "onchange",
    "onclick",
    "ondblclick",
    "onerror",
    "onfocus",
    "oninput",
    "onkeydown",
    "onkeypress",
    "onkeyup",
    "onload",
    "onmousedown",
    "onmouseout",
    "onmouseover",
    "onmouseup",
    "onsubmit",
    "open",
    "ping",
    "placeholder",
    "poster",
    "preload",
    "referrerpolicy",
    "rel",
    "reversed",
    "role",
    "rowspan",
    "sandbox",
    "scope",
    "scrolling",
    "size",
    "sizes",
    "span",
    "src",
    "srcdoc",
    "srcset",
    "start",
    "style",
    "tabindex",
    "target",
    "title",
    "type",
    "valign",
    "value",
    "width",
];

/// Why an element can never be permitted, if it cannot.
fn refused_element(name: &str) -> Option<&'static str> {
    if ELEMENTS.binary_search(&name).is_ok() {
        None
    } else if let Some((_, why)) = NEVER.iter().find(|(never, _)| *never == name) {
        Some(why)
    } else if name.contains(|c: char| c.is_ascii_uppercase()) {
        Some("must be in lowercase")
    } else {
        Some("is not an HTML element")
    }
}

/// The error of a refused name.
fn refused(reason: &str) -> InvalidValue {
    InvalidValue::BadHtml {
        reason: reason.to_owned(),
    }
}

/// The name of an HTML element that content may hold when the site permits it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementName(String);

impl ElementName {
    /// Checks an element's name.
    ///
    /// ```
    /// # use domain::html::ElementName;
    /// assert!(ElementName::parse("iframe").is_ok());
    /// assert!(ElementName::parse("script").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadHtml`], with the reason, for an element that runs script, loads a
    /// plug-in, belongs in a page's head, changes the whole page, or is read differently by each
    /// browser; for a name with capitals; and for one HTML does not have.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        refused_element(text).map_or_else(|| Ok(Self(text.to_owned())), |why| Err(refused(why)))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of the HTML element `name`, in lowercase, whether or not it can be permitted;
    /// `None` when HTML has no such element, so `name` may be any text.
    #[must_use]
    pub fn known(name: &str) -> Option<&'static str> {
        ELEMENTS
            .iter()
            .chain(NEVER.iter().map(|(never, _)| never))
            .find(|known| **known == name)
            .copied()
    }
}

/// The name of an attribute that content may hold when the site permits it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttributeName(String);

impl AttributeName {
    /// The most characters a name may have.
    pub const MAX: usize = 64;

    /// Checks an attribute's name: 1 to 64 lowercase letters, digits, and hyphens.
    ///
    /// ```
    /// # use domain::html::AttributeName;
    /// assert!(AttributeName::parse("class").is_ok());
    /// assert!(AttributeName::parse("onclick").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadHtml`], with the reason, for another name, an event handler (`on…`), what HTMX
    /// runs ([`HtmxUse::Code`]), `srcdoc`, `ping`, and `http-equiv`.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let named = (1..=Self::MAX).contains(&text.len())
            && text
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'));
        if !named {
            return Err(refused(
                "must be 1 to 64 lowercase letters, digits, and hyphens",
            ));
        }
        match text {
            "srcdoc" => Err(refused("can never be permitted: it holds a whole document")),
            "ping" => Err(refused(
                "can never be permitted: it reports visitors' clicks",
            )),
            "http-equiv" => Err(refused("can never be permitted: it changes the page")),
            _ if text.starts_with("on") || htmx_use(text) == Some(HtmxUse::Code) => {
                Err(refused(SCRIPT))
            }
            _ => Ok(Self(text.to_owned())),
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of the HTML attribute `name`, in lowercase, whether or not it can be permitted;
    /// `None` when it is not a common one, so it may be any text.
    #[must_use]
    pub fn known(name: &str) -> Option<&'static str> {
        KNOWN_ATTRIBUTES
            .iter()
            .find(|known| **known == name)
            .copied()
    }

    /// What the address it holds is for; `None` when it holds none.
    #[must_use]
    pub fn address_use(&self) -> Option<AddressUse> {
        address_use(&self.0)
    }
}

/// What an attribute of HTMX holds that a value must not decide freely
/// (specs/089-page-feed-repairs research R7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HtmxUse {
    /// What HTMX runs as script, all or in part, or reads as instructions with addresses in them.
    Code,
    /// An address that HTMX asks or shows.
    Address,
}

/// What the attribute `name`, in lowercase, holds for HTMX 1 and 2 and their extensions for server events and
/// web sockets, with or without `data-` before it; `None` for any other.
///
/// ```
/// use domain::html::{HtmxUse, htmx_use};
///
/// assert_eq!(htmx_use("hx-on:click"), Some(HtmxUse::Code));
/// assert_eq!(htmx_use("data-hx-get"), Some(HtmxUse::Address));
/// assert_eq!(htmx_use("hx-target"), None);
/// ```
#[must_use]
pub fn htmx_use(name: &str) -> Option<HtmxUse> {
    match name.strip_prefix("data-").unwrap_or(name) {
        "hx-on" | "hx-vals" | "hx-vars" | "hx-headers" | "hx-request" | "hx-trigger" | "hx-sse"
        | "hx-ws" => Some(HtmxUse::Code),
        "hx-get" | "hx-post" | "hx-put" | "hx-patch" | "hx-delete" | "hx-push-url"
        | "hx-replace-url" | "sse-connect" | "ws-connect" => Some(HtmxUse::Address),
        other if other.starts_with("hx-on:") || other.starts_with("hx-on-") => Some(HtmxUse::Code),
        _ => None,
    }
}

/// What the address in the attribute `name` is for, on any element; `None` when it holds none.
pub(super) fn address_use(name: &str) -> Option<AddressUse> {
    match name {
        "href" | "action" | "formaction" | "cite" | "longdesc" => Some(AddressUse::Link),
        "src" | "srcset" | "poster" | "background" | "data" | "lowsrc" | "dynsrc" | "codebase"
        | "classid" | "archive" | "manifest" | "profile" | "imagesrcset" | "attributionsrc" => {
            Some(AddressUse::Load)
        }
        _ => None,
    }
}

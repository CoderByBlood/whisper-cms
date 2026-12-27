//! The filters and tests that templates may use (research R11). Every template language maps its
//! names onto these.

/// A filter: a function that a template applies to a value, such as `{{ title|upper }}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Filter {
    /// Its name.
    pub name: &'static str,
    /// Its arguments, as a template writes them, or `""`.
    pub arguments: &'static str,
    /// What it gives.
    pub gives: &'static str,
}

/// Every filter, in the order of the documentation.
pub const FILTERS: &[Filter] = &[
    Filter {
        name: "default",
        arguments: "(value)",
        gives: "`value` if the value is missing or empty",
    },
    Filter {
        name: "length",
        arguments: "",
        gives: "the number of items, fields, or characters",
    },
    Filter {
        name: "lower",
        arguments: "",
        gives: "the text in small letters",
    },
    Filter {
        name: "upper",
        arguments: "",
        gives: "the text in capitals",
    },
    Filter {
        name: "trim",
        arguments: "",
        gives: "the text without whitespace at its start and end",
    },
    Filter {
        name: "truncate",
        arguments: "(n)",
        gives: "at most `n` characters, ending in `…` when shortened",
    },
    Filter {
        name: "join",
        arguments: "(between)",
        gives: "the items as text, with `between` between them",
    },
    Filter {
        name: "first",
        arguments: "",
        gives: "the first item",
    },
    Filter {
        name: "last",
        arguments: "",
        gives: "the last item",
    },
    Filter {
        name: "items",
        arguments: "",
        gives: "the fields as a list of `key` and `value`, in the order of their names",
    },
    Filter {
        name: "date",
        arguments: "(format)",
        gives: "a date in RFC 3339 shown with `strftime` codes in the site's time zone",
    },
    Filter {
        name: "rss_date",
        arguments: "",
        gives: "a date in RFC 3339 as an RSS feed writes it, in UTC",
    },
    Filter {
        name: "atom_date",
        arguments: "",
        gives: "a date in RFC 3339 as an Atom feed writes it, in UTC",
    },
    Filter {
        name: "number",
        arguments: "(decimals)",
        gives: "the number with `decimals` digits after `.`",
    },
    Filter {
        name: "urlencode",
        arguments: "",
        gives: "the text encoded for the query of an address",
    },
    Filter {
        name: "css",
        arguments: "",
        gives: "a colour or a number for a style, and nothing for a missing value; anything else stops the rendering",
    },
    Filter {
        name: "picture",
        arguments: "(sizes=…, class=…, loading=…)",
        gives: "the `<img>` of a medium with its text, and nothing for a missing value; each argument can be left out",
    },
    Filter {
        name: "file_size",
        arguments: "",
        gives: "a number of bytes as people say it, such as `12 KB`, and nothing for a missing value",
    },
    Filter {
        name: "escape",
        arguments: "",
        gives: "the value unchanged: every output is escaped already",
    },
    Filter {
        name: "e",
        arguments: "",
        gives: "the value unchanged, as `escape`",
    },
];

/// Every test, such as `{% if post.image is defined %}`, in the order of the documentation.
pub const TESTS: &[Filter] = &[
    Filter {
        name: "defined",
        arguments: "",
        gives: "whether the value is there",
    },
    Filter {
        name: "undefined",
        arguments: "",
        gives: "whether the value is missing",
    },
    Filter {
        name: "none",
        arguments: "",
        gives: "whether the value is `none`",
    },
    Filter {
        name: "empty",
        arguments: "",
        gives: "whether the value is missing, or empty text, list, or fields",
    },
    Filter {
        name: "even",
        arguments: "",
        gives: "whether the number is even",
    },
    Filter {
        name: "odd",
        arguments: "",
        gives: "whether the number is odd",
    },
    Filter {
        name: "in",
        arguments: "(values)",
        gives: "whether the value is one of `values`",
    },
];

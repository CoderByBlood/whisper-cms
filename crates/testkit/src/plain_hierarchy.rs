//! The names of the templates for a page, read plainly from the table of specs/032-default-theme: the
//! definition that the host's choice is checked against (SC-006). It shares no code with `domain`.

/// The table: what a page shows, and the names for it. `{type}` is the declared type or taxonomy, `{path}`
/// the slugs of what is shown with those above it, and `{last}` its own slug.
const TABLE: [(&str, &str); 12] = [
    ("posts", "home index"),
    (
        "post",
        "single-post-{last} single-post single singular index",
    ),
    ("page", "page-{last} page singular index"),
    (
        "item",
        "single-{type}-{last} single-{type} single singular index",
    ),
    (
        "category",
        "category-{path} category-{last} category archive index",
    ),
    ("tag", "tag-{path} tag-{last} tag archive index"),
    (
        "term",
        "taxonomy-{type}-{path} taxonomy-{type}-{last} taxonomy-{type} taxonomy archive index",
    ),
    ("listing", "archive-{type} archive index"),
    ("author", "author-{last} author archive index"),
    ("date", "date archive index"),
    ("search", "search index"),
    ("nothing", "404 index"),
];

/// A page, as the table knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlainPage {
    /// The row of the table, such as `category`.
    pub shows: &'static str,
    /// The declared type or taxonomy.
    pub of: String,
    /// Its slugs, those above it first.
    pub path: Vec<String>,
    /// Whether it is the front page.
    pub front: bool,
    /// The template that its file asks for, if the theme offers it for such items.
    pub offered: Option<String>,
}

/// The names of the templates for `page`, the first one first.
#[must_use]
pub fn plain_names(page: &PlainPage) -> Vec<String> {
    let row = TABLE.iter().find(|(shows, _)| *shows == page.shows);
    let row = row.map_or("", |(_, names)| names);
    let slugs: Vec<String> = page.path.iter().map(|slug| written(slug)).collect();
    let last = slugs.last().cloned().unwrap_or_default();
    let mut names = Vec::new();
    if page.front {
        names.push("front-page".to_owned());
    }
    names.extend(page.offered.clone());
    names.extend(row.split(' ').map(|name| {
        name.replace("{type}", &page.of)
            .replace("{path}", &slugs.join("/"))
            .replace("{last}", &last)
    }));
    let mut fitting: Vec<String> = Vec::new();
    for name in names {
        if can_be(&name) && !fitting.contains(&name) {
            fitting.push(name);
        }
    }
    fitting
}

/// Whether a theme can have a template of HTML with `name`: its file has at most 200 bytes and eight parts,
/// and each part is a name that every system can have.
fn can_be(name: &str) -> bool {
    let file = format!("templates/{name}.html");
    let fits = |part: &str| {
        let stem = part.split('.').next().unwrap_or_default();
        !part.starts_with('.') && !["con", "prn", "aux", "nul", "com1", "lpt1"].contains(&stem)
    };
    let another = name.strip_suffix(".xml").is_some();
    file.len() <= 200 && file.split('/').count() <= 8 && file.split('/').all(fits) && !another
}

/// `slug` as the name of a file has it.
fn written(slug: &str) -> String {
    if slug.is_ascii() {
        slug.to_owned()
    } else {
        format!("xn--{}", punycode(slug))
    }
}

/// Punycode, as RFC 3492 §6.3 describes it, with the numbers that §5 gives.
fn punycode(text: &str) -> String {
    let mut out: String = text.chars().filter(char::is_ascii).collect();
    let basic = u32::try_from(out.len()).unwrap_or(0);
    if basic > 0 {
        out.push('-');
    }
    let mut others: Vec<u32> = text
        .chars()
        .filter(|c| !c.is_ascii())
        .map(u32::from)
        .collect();
    others.sort_unstable();
    others.dedup();
    let (mut next, mut delta, mut bias, mut handled) = (128_u32, 0_u32, 72_u32, basic);
    for code in others {
        delta += (code - next) * (handled + 1);
        for c in text.chars().map(u32::from) {
            if c < code {
                delta += 1;
            }
            if c == code {
                digits(delta, bias, &mut out);
                bias = adapted(delta, handled + 1, handled == basic);
                delta = 0;
                handled += 1;
            }
        }
        delta += 1;
        next = code + 1;
    }
    out
}

/// Appends `delta` as digits of base 36, of which each has a threshold.
fn digits(delta: u32, bias: u32, out: &mut String) {
    let mut rest = delta;
    let mut place = 36_u32;
    loop {
        let threshold = place.saturating_sub(bias).clamp(1, 26);
        if rest < threshold {
            out.extend(digit(rest));
            return;
        }
        out.extend(digit(threshold + (rest - threshold) % (36 - threshold)));
        rest = (rest - threshold) / (36 - threshold);
        place += 36;
    }
}

/// `a` to `z`, then `0` to `9`.
fn digit(value: u32) -> Option<char> {
    char::from_digit(if value < 26 { value + 10 } else { value - 26 }, 36)
}

/// The bias after `delta`, with which `count` letters are written.
fn adapted(delta: u32, count: u32, first: bool) -> u32 {
    let mut delta = if first { delta / 700 } else { delta / 2 };
    delta += delta / count;
    let mut place = 0;
    while delta > 455 {
        delta /= 35;
        place += 36;
    }
    place + 36 * delta / (delta + 38)
}

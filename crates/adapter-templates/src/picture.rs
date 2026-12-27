//! The filter `picture`, which writes the `<img>` of a medium (specs/037-media-references research R11).

use domain::media::{PictureSize, Shown, Variant};
use minijinja::value::{Kwargs, Value, ValueKind};
use minijinja::{Error, State};

use crate::escape::{INVALID, allowed, charge, escape_into};
use crate::filters::{textual, wrong};
use crate::object::Html;

/// The `<img>` of the medium `value`, with everything in it escaped. Without an address, or if the medium is no
/// picture, its text or else its name; and nothing for a missing value.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the engine gives a filter its arguments so"
)]
pub(crate) fn picture(
    state: &State<'_, '_>,
    value: &Value,
    arguments: Kwargs,
) -> Result<Value, Error> {
    let sizes = argument(&arguments, "sizes")?;
    let class = argument(&arguments, "class")?;
    let loading = argument(&arguments, "loading");
    let loading = loading.and_then(|way| arguments.assert_all_used().map(|()| way))?;
    if { loading.as_deref() }.is_some_and(|way| !matches!(way, "lazy" | "eager")) {
        return Err(wrong("the argument `loading`, which is `lazy` or `eager`,"));
    }
    if value.is_undefined() || value.is_none() {
        return Ok(Value::from(""));
    }
    let name = text_of(value, "name")?;
    let name = name.ok_or_else(|| wrong("a value that is no medium"))?;
    let alt = text_of(value, "alt")?;
    let address = text_of(value, "address")?;
    let Some((address, alt)) = address.zip(alt.clone()) else {
        return Ok(Value::from(alt.unwrap_or(name)));
    };
    let shown = shown(value, address)?;
    let known = shown.attributes();
    let sizes = sizes.filter(|_| known.iter().any(|(name, _)| *name == "srcset"));
    let own = [("src", Some(shown.address)), ("alt", Some(alt))];
    let given = [("sizes", sizes), ("class", class), ("loading", loading)];
    let known = known.into_iter().map(|(name, value)| (name, Some(value)));
    let mut html = String::from("<img");
    let all = own.into_iter().chain(known).chain(given);
    let mut all = all.filter_map(|(name, value)| value.map(|value| (name, value)));
    let written = all.try_for_each(|(name, value)| {
        html.push(' ');
        html.push_str(name);
        html.push_str("=\"");
        escape_into(&mut html, &value).map(|()| html.push('"'))
    });
    html.push('>');
    let written = written.map_err(Error::from);
    { written.and_then(|()| charge(state, html.len())) }.map(|()| Html::written(html))
}

/// The argument `name`, if it is given and not missing.
fn argument(arguments: &Kwargs, name: &str) -> Result<Option<String>, Error> {
    let value = arguments.get::<Option<Value>>(name);
    value.and_then(|value| value.as_ref().map_or(Ok(None), there))
}

/// The text `name` of `medium`, if it has one.
fn text_of(medium: &Value, name: &str) -> Result<Option<String>, Error> {
    if medium.kind() == ValueKind::Map {
        medium.get_attr(name).and_then(|value| there(&value))
    } else {
        Err(wrong("a value that is no medium"))
    }
}

/// The text of `value`, if it is not missing.
fn there(value: &Value) -> Result<Option<String>, Error> {
    let missing = value.is_undefined() || value.is_none();
    (!missing)
        .then(|| textual(value).map(Into::into))
        .transpose()
}

/// What is known of `medium`, which is at `address`. An address that no page may have is none that leads anywhere.
fn shown(medium: &Value, address: String) -> Result<Shown, Error> {
    let number = |of: &Value, name| {
        let number = of.get_attr(name).and_then(u64::try_from);
        number.unwrap_or(0)
    };
    let mut variants = Vec::new();
    let listed = medium.get_attr("variants").and_then(|listed| {
        let is_there = !listed.is_undefined();
        is_there.then(|| listed.try_iter()).transpose()
    })?;
    for variant in listed.into_iter().flatten() {
        let width = u16::try_from(number(&variant, "width")).unwrap_or(0);
        let at = text_of(&variant, "address")?.filter(|at| allowed(at));
        variants.extend(
            at.filter(|_| width > 0)
                .map(|address| Variant { address, width }),
        );
    }
    let pixels = PictureSize::new(number(medium, "width"), number(medium, "height"));
    let safe = allowed(&address);
    Ok(Shown {
        address: if safe { address } else { INVALID.to_owned() },
        pixels,
        variants: if safe { variants } else { Vec::new() },
    })
}

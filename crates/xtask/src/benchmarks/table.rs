//! Plain tables, counts, and times for the benchmarks' reports.

/// On which side the text of a column stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Align {
    Left,
    Right,
}

/// `rows` under `columns`, each column as wide as its widest text and two spaces apart, without
/// spaces at the ends of lines.
pub(super) fn aligned(columns: &[(&str, Align)], rows: Vec<Vec<String>>) -> String {
    let head = columns
        .iter()
        .map(|(title, _)| (*title).to_owned())
        .collect();
    let lines: Vec<Vec<String>> = std::iter::once(head).chain(rows).collect();
    let width = |column: usize| {
        lines
            .iter()
            .filter_map(|line| line.get(column))
            .map(|cell| cell.chars().count())
            .max()
            .unwrap_or_default()
    };
    let widths: Vec<(usize, Align)> = columns
        .iter()
        .enumerate()
        .map(|(column, (_, align))| (width(column), *align))
        .collect();
    lines.iter().fold(String::new(), |text, line| {
        let cells: Vec<String> = line
            .iter()
            .zip(&widths)
            .map(|(cell, (width, align))| match align {
                Align::Left => format!("{cell:<width$}"),
                Align::Right => format!("{cell:>width$}"),
            })
            .collect();
        text + cells.join("  ").trim_end() + "\n"
    })
}

/// `number` with a comma between its thousands.
pub(super) fn count(number: u64) -> String {
    let digits = number.to_string();
    let length = digits.len();
    digits
        .chars()
        .enumerate()
        .fold(String::new(), |mut text, (at, digit)| {
            if at > 0 && (length - at).is_multiple_of(3) {
                text.push(',');
            }
            text.push(digit);
            text
        })
}

/// A time given in nanoseconds, in the unit that suits it.
pub(super) fn nanoseconds(time: f64) -> String {
    [(1e9, "s"), (1e6, "ms"), (1e3, "µs")]
        .into_iter()
        .find(|(unit, _)| time >= *unit)
        .map_or_else(
            || format!("{time:.2} ns"),
            |(unit, name)| format!("{:.2} {name}", time / unit),
        )
}

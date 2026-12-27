//! Contract tests of where the settings of problems are written.

use std::path::{Path, PathBuf};

use application::configuration::{
    Key, Node, Position, Problem, ProblemCode, SourceFile, Value, located,
};

const fn at(line: u32, value: Value) -> Node {
    let position = Position::new(line, 3);
    Node { position, value }
}

fn table(line: u32, entries: Vec<(&str, Node)>) -> Node {
    let entries = entries.into_iter().map(|(name, node)| {
        let key = Key {
            name: name.to_owned(),
            position: node.position,
        };
        (key, node)
    });
    at(line, Value::Table(entries.collect()))
}

/// `site.toml` with a menu whose first entry has one below it.
fn source() -> SourceFile {
    let item = at(6, Value::String("pages/about".to_owned()));
    let below = at(4, Value::Array(vec![table(5, vec![("item", item)])]));
    let main = at(2, Value::Array(vec![table(3, vec![("below", below)])]));
    SourceFile {
        path: PathBuf::from("site.toml"),
        root: table(1, vec![("menus", table(1, vec![("main", main)]))]),
    }
}

fn problem(file: &str, setting: &str) -> Problem {
    Problem::new(ProblemCode::UnknownItem, Path::new(file), "wrong").setting(setting)
}

/// The line that the problem of `setting` in `file` has then.
fn line(file: &str, setting: &str) -> Option<u32> {
    let found = located(vec![problem(file, setting)], &source());
    assert_eq!(found.len(), 1);
    let position = found.first().and_then(|problem| problem.position);
    position.map(|position| position.line)
}

#[test]
fn a_setting_is_found_where_its_value_is_written() {
    assert_eq!(line("site.toml", "menus.main[0].below[0].item"), Some(6));
    assert_eq!(line("site.toml", "menus.main[0]"), Some(3));
}

#[test]
fn what_is_not_written_there_has_no_position() {
    for setting in [
        "menus.other",
        "menus.main[1]",
        "menus.main.first",
        "menus.main[0].below[0].item.more",
    ] {
        assert_eq!(line("site.toml", setting), None, "{setting}");
    }
    assert_eq!(line("policy/roles.toml", "menus.main"), None);
    let none = Problem::new(ProblemCode::UnknownItem, Path::new("site.toml"), "wrong");
    assert_eq!(located(vec![none.clone()], &source()), [none]);
}

#[test]
fn a_position_that_is_known_stays() {
    let known = Position::new(9, 9);
    let problem = problem("site.toml", "menus.main").at(known);
    assert_eq!(located(vec![problem.clone()], &source()), [problem]);
}

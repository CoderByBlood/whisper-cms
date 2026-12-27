//! Where a setting is written, for problems that are found only after its file was read.

use super::{Node, Position, Problem, SourceFile, Value};

/// `problems`, each with the position of its setting in `source`, if it is about that file, has none yet, and
/// the setting is written there. Settings are named as problems name them, such as
/// `menus.main[1].below[0].item`.
#[must_use]
pub fn located(problems: Vec<Problem>, source: &SourceFile) -> Vec<Problem> {
    let place = |problem: &Problem| {
        let open = problem.file == source.path && problem.position.is_none();
        let setting = problem.setting.as_deref().filter(|_| open)?;
        position(&source.root, setting)
    };
    let problems = problems.into_iter();
    problems
        .map(|problem| match place(&problem) {
            Some(position) => problem.at(position),
            None => problem,
        })
        .collect()
}

/// Where the value of `setting` begins below `root`.
fn position(root: &Node, setting: &str) -> Option<Position> {
    let steps = setting.split(['.', '[', ']']);
    let mut steps = steps.filter(|step| !step.is_empty());
    let node = steps.try_fold(root, |node, step| match &node.value {
        Value::Table(entries) => {
            let mut entries = entries.iter();
            entries.find_map(|(key, value)| (key.name == step).then_some(value))
        }
        Value::Array(nodes) => nodes.get(step.parse::<usize>().ok()?),
        _ => None,
    });
    node.map(|node| node.position)
}

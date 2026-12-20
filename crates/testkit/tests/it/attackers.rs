//! The hostile modules are modules, each with a name of its own, and the random ones are too.

use std::collections::BTreeSet;

use testkit::attackers::{Attacker, attackers};
use testkit::random_modules;

#[test]
fn every_attacker_is_a_module_of_its_own() {
    for attacker in attackers() {
        let module = attacker.module();
        assert!(module.starts_with(b"\0asm\x01"), "{}", attacker.name);
    }
    let names: BTreeSet<_> = attackers().iter().map(|attacker| attacker.name).collect();
    let modules: BTreeSet<_> = attackers().iter().map(Attacker::module).collect();
    assert_eq!(names.len(), attackers().len());
    assert_eq!(modules.len(), attackers().len());
}

#[test]
fn a_seed_always_gives_the_same_random_module_and_others_give_others() {
    let modules: Vec<_> = (0..50).map(random_modules::module).collect();
    let again: Vec<_> = (0..50).map(random_modules::module).collect();
    assert_eq!(modules, again);
    assert!(
        modules
            .iter()
            .all(|module| module.starts_with(b"\0asm\x01"))
    );
    let different: BTreeSet<_> = modules.iter().collect();
    assert!(different.len() > 45, "{}", different.len());
    let importing = modules.iter().filter(|module| {
        let name = b"whispercms:log";
        module.windows(name.len()).any(|part| part == name)
    });
    assert!(importing.count() > 10);
}

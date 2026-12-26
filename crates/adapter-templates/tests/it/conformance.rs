//! The adapter keeps the rules of every template engine.

use adapter_templates::Templates;

#[test]
fn the_engine_keeps_the_rules_of_template_engines() {
    assert_eq!(
        testkit::conformance::template_engine::check(&Templates),
        Ok(())
    );
}

#[test]
fn the_engine_keeps_the_rules_of_jinja() {
    assert_eq!(
        testkit::conformance::template_engine::check_jinja(&Templates),
        Ok(())
    );
}

#[test]
fn the_engine_finds_every_problem_of_jinja() {
    assert_eq!(
        testkit::conformance::template_engine::check_problems(&Templates),
        Ok(())
    );
}

#[test]
fn the_engine_keeps_every_rendering_within_its_limits() {
    assert_eq!(
        testkit::conformance::template_engine::check_limits(&Templates),
        Ok(())
    );
}

#[test]
fn the_engine_gives_a_child_theme_the_templates_of_its_parent() {
    assert_eq!(
        testkit::conformance::template_engine::check_child(&Templates),
        Ok(())
    );
}

//! What work and memory rendering takes: specs/023-template-engine SC-002 and SC-004, which calibrate
//! `TemplateLimits::WORK`.

use testkit::blog::{BLOG, post};

use crate::too_long::{compiled, render};

/// SC-002: a typical post page takes less than one hundredth of the work that a rendering may do.
#[test]
fn a_post_page_takes_a_hundredth_of_the_work() {
    let templates = compiled(BLOG);
    let context = post();
    let page = render(&templates, "post", &context).unwrap();
    assert!(page.len() > 5_000, "{page}");
    // A hundred of them, with their menus, fit in the work of one rendering.
    let hundred = render(&templates, "hundred", &context).map(|out| out.len());
    assert!(
        hundred.is_ok_and(|length| length > 100 * page.len() / 2),
        "{hundred:?}"
    );
}

/// Unix only, for `ps`.
#[cfg(unix)]
mod memory {
    #![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

    use adapter_templates::Templates;
    use application::templates::{RenderSettings, TemplateEngine};
    use domain::configuration::TimeZoneName;
    use domain::template::{TemplateName, Value};

    use crate::too_long::{TOO_LONG, compiled, render};

    /// The memory of this process in kilobytes, as `ps` shows it.
    fn memory() -> u64 {
        let shown = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&shown.stdout)
            .trim()
            .parse()
            .unwrap()
    }

    /// SC-004: whatever a template writes takes at most 8 MiB more memory.
    #[test]
    fn a_template_that_works_too_long_takes_little_memory() {
        let templates = compiled(TOO_LONG);
        let context = Value::fields([]);
        for (name, _) in TOO_LONG {
            render(&templates, name, &context).unwrap_err();
            let before = memory();
            let mut out = String::new();
            let failure = Templates.render(
                &templates,
                &TemplateName::new(name).unwrap(),
                &context,
                &RenderSettings::new(&TimeZoneName::utc()),
                &mut out,
            );
            let grown = memory().saturating_sub(before);
            failure.unwrap_err();
            println!("{name}: {} bytes written, {grown} KB more", out.len());
            assert!(grown <= 8 * 1024, "{name}: {grown} KB");
        }
    }
}

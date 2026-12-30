# Quickstart: Checking the Repairs

Needs the toolchain of `docs/contributing/engineering-standards.md`. Contracts: [library API](contracts/library-api.md), [what authors see](contracts/templates.md).

1. **Guard**: `cargo nextest run -p adapter-templates`: every case of research R1, what stays possible, random templates
2. **Cleaning**: `cargo nextest run -p adapter-markup`: comments, end tags, insertions, `scan` against the tokenizer
3. **HTMX names and settings**: `cargo nextest run -p domain -E 'test(html)'`
4. **Index of another version**: `cargo nextest run -p application -p adapter-index -E 'test(program) or test(build)'`, and `-p whisper -E 'test(renewed)'`
5. **Feeds of content with parents**: `cargo nextest run -p application -E 'test(entries)'`: full texts are counted
6. **Speeds**, in a release build, one at a time: `cargo nextest run --profile timing --release --locked -E 'test(templates_timing) or test(complexity_timing) or test(feeds_timing) or test(index_timing)'`
7. **By hand**: `whisper theme render` with `<div on{# #}click="{{ x }}">` is refused, with line 1 and that the value is in an event attribute.
8. **SC-003**: the pages of the default theme, of the example themes, and of the guide's examples are the same as those of the commit before. Unpack that commit with `git archive` into a folder of its own. In both, write the pages with `WHISPER_PAGES=<file> cargo nextest run --release -p whisper -E 'test(=accessibility::every_page_can_be_used_without_seeing_it)'`, and compare the files. For the themes of the examples and the guide, have both write each template and what the guard made of it, in `rewrite` of `adapter-templates`, while the tests of `whisper` run, and compare what they wrote for the same template.
9. **SC-006**: the five runs of the timing part on the pull request show at most 40 ms and 16 %.

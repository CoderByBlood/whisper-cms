# Contract: library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Every public item in [data-model.md](../data-model.md) is a contract, tested through its public
signature in `crates/<crate>/tests/` or doctests.

| Item | Contract |
| ---- | -------- |
| `Slug`, `ContentTitle`, `Excerpt`, `FeaturedImage`, `ContentPath` | Accept exactly their rules; a refused slug suggests a valid one when one exists. Property tests: every suggestion is valid, and printed forms parse to equal values. |
| `WrittenDate`, `ContentDate`, `Dates` | `ContentDate` is an instant, displayed in UTC; `parse` accepts only UTC. `WrittenDate` reads every TOML date-time form; `ContentDate::new` gives its instant for a zone, the same on every platform; gaps and repeats are refused; a day never is. |
| `Post::new`, `Page::new` | A published post without a date cannot be built. |
| `ContentSet::check` | Every conflict, in item order, independent of the order items are given in; time proportional to the number of items. |
| `split` | Total: any bytes give a `Split` or a `SplitError`. Delimiter, front matter, delimiter, and body together are the whole input. |
| `FrontMatter` (port) | `parse(format, text) -> Result<Node, Vec<(Position, String)>>` and `render(format, &ContentItem) -> String`. Conformance suite `testkit::conformance::front_matter`, run against `FakeFrontMatter` and `DocumentFrontMatter`: the same fields in both formats give the same values; duplicate keys and syntax errors have positions; `render` then `parse` gives the same item. |
| `ContentFiles` (port) | `entries(&Path) -> Result<Vec<ContentEntry>, ReadError>` and `read(&Path, limit) -> Result<Vec<u8>, ReadError>`. Conformance suite `testkit::conformance::content_files`, run against `FakeContentFiles` and `ContentDirectory`: every entry below the folder, in order of its path compared component by component; links are listed and never followed; nothing is written. |
| `validate_content_file(id, path, bytes, front_matter, zone)` | The `ContentFile`, or every problem of that file alone. Pure. |
| `write_content_file(front_matter, &ContentFile) -> String` | Reads back as an equal `ContentFile`. |
| `check_content(files, front_matter, metrics, repository, zone, policy)` | `policy: Option<&PolicySet>`. Every item and problem, in path order. Reads only under `content/` and, since feature 37, `media/`; writes nothing. Emits the span and counter of research R12. |
| `POST_SCHEMA`, `PAGE_SCHEMA` | The tables in `docs/guide/content.md` list the same fields, types, defaults, and allowed values (test). |

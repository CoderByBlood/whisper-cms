# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

## `application::themes` (new; a root of `request-path.toml`)

| Item | Contract |
|------|----------|
| `ActiveTheme<L, T>` | the manifest with its `Routes`, the prepared module, the templates, and the `Assets`; made by `ActiveTheme::of(&mut LoadedExtensions, &ExtensionId, base) -> Option<Self>`. `asset(&RequestPath)` and `assets() -> &AssetAddresses` give files and their addresses |
| `Themes` | what a server has for answering: ports, the active theme if there is one, and the built-in pages |
| `answer(themes, &SiteView, &Wanted, &RequestFacts) -> Result<Shown, AnswerError>` | chooses the route, builds the request, invokes the handler, checks the answer, and renders. `Shown` is `Page`, `Redirect`, `BuiltIn` (a built-in page, with why), `Failed { reason }`, `Unavailable { retry }`; the last two only for the theme's own addresses. Never panics; never gives part of a page. Runs in `whisper.theme.answer` |
| `BuiltInPages<T>` | `compile(engine, sources) -> Option<Self>`; without them, an address that needs one gets 500. Runs no extension |
| `check_site(file, theme: Option<&ExtensionId>, &InstalledExtensions) -> (Option<Problem>, Option<Notice>)` | the problem of `site.theme`, or that themes are installed and none is named |
| `check_addresses((file, repository), &SiteConfiguration, &InstalledExtensions, &CheckedContent) -> Vec<Problem>` | `route-taken`, at most one for each route, and `assets-taken` |
| `NotShown` | `NotInstalled`, `NotATheme`, or `Refused`: why the named theme does not show the site |

## Changed ports

| Port | Change |
|------|--------|
| `Answers` | `find(path, moment) -> Finding` and `answer(finding, asked: impl FnOnce() -> RequestFacts, moment) -> Answer`; `Answer` gains `Page(SitePage)`, `BuiltIn(SitePage)`, `ThemeFailed { reason }`, and `ThemeUnavailable { retry }`, and loses `NoTheme`. An asset is `Media`, which gains `lasting` |
| `Sandbox::run` | also takes `&mut impl Surroundings`; `Invocation` gains `answer: Option<Vec<u8>>` |
| `Surroundings` (new trait) | `find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal>`, `asset(&self, name) -> Option<&str>`; `NoSurroundings` refuses everything |
| `RequestPhases` | the phase `answer(proposed, make, facts) -> (Answered, R)` follows `propose`; the types allow no other order. `observes` is gone: facts are closures, called when a handler needs them |
| `TemplateEngine` | `compile` also takes the assets; `render` takes `RenderSettings { time_zone, assets }` |
| `RenderedItems` | also keeps counts of listings and archives: `get_or_count` |
| `SiteFiles` (was `MediaFiles`) | `find` takes a `ServedPath`, of `media/` or of the theme's assets |
| `PackageFolder::replace` | for a theme, `templates/` and `assets/` hold exactly the given files afterwards |
| `Toolchain::compile` | `Built` gains the kind and the routes |

## Functions

| Item | Contract |
|------|----------|
| `extensions::invoke_judged(ports, &Invocable, call, surroundings, now, judge) -> (Judged<R>, Option<Invocation>)` | as `invoke`, but a function turns the invocation into its result, and may make it a failure, before the extension's health is updated |
| `extensions::load_installed` | takes the active theme's name; other themes are checked and not prepared or run |
| `index::index_files((files, top), &commit, formats, store, metrics, rules)` | builds an index from files without a history |
| `extensions::run_theme_trial` | runs a theme's test files against a `TrialSite` |
| `Visitors::count(target, kind)`, `kinds(target)`, `held(target, kind, offset, limit)` | how many items visitors see in a listing or archive, of which types, and a page of them |
| `starter::paths(kind, language)`, `files(spec, template)` | the files of a new project, of either kind |

Each changed port keeps its conformance suite in `testkit`, extended. `Surroundings` is implemented only in `application`, and its fake and suite are new in `testkit`.

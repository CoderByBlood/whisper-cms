# Contract: Library

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

| Item | Behaviour |
| ---- | --------- |
| `domain::component::Form::parse(text, values, inside, inline) -> Result<Form, Vec<FormProblem>>` | Every problem with its place. Pure, total, linear in the text |
| `Form::show(&self, values, zone) -> Vec<Piece>` | Pieces of HTML: beginnings with attributes, ends, texts, the place of the inside. Values are only in texts and values of attributes. Pure and total |
| `Component::read(&self, attributes) -> Result<Values, Vec<ValueProblem>>` | Reads typed values from texts. Pure |
| `Component::example(&self, tag) -> String` | A use that fits the declaration. Pure |
| `Components::new(offers) -> Components`, `find(tag) -> Found` | `Found` is a component, `Taken`, `Unknown`, or `Missing`; `tags()` gives those from which `review` takes the nearest. Pure; the same whatever the order of the offers |
| `application::content::check_content` | Also reads `content/patterns/` and checks uses. Only patterns themselves can make content invalid |
| `application::components::review(content, components, installed) -> (Vec<Problem>, Vec<Notice>)` | The errors and notices of [configuration](configuration.md) |
| `application::components::site_components(ports, top, policy) -> Components` | Those of the sound and trusted plugins. Reads only manifests if none has components |
| `application::components::list(components, content, only) -> Result<Vec<ListedComponent>, UnknownComponent>` | `whisper component list` |
| `domain::template::CleanedHtml::components()`, `with_forms(form)` | HTML of a body knows the components in it. `with_forms` asks for each, from the inside out, and gives HTML that no form can be put into again. Pure |
| `application::themes::compose` | Not public. Puts a theme's forms into each HTML of the context that a page's template gets, so nothing else has them. A failure costs one component. Without uses, or without such templates, the context stays the same and nothing is copied |
| `application::themes::unused_forms(top, theme, installed, components) -> Vec<Notice>` | `component-form-not-used` |

## Ports, changed

| Port | Change |
| ---- | ------ |
| `ContentMarkup::inspect(body, rules)` | `rules` has the permitted HTML and the components. The report has the uses, with the names of patterns, and also ends that nothing begins; what is wrong with them is told by `render` |
| `ContentMarkup::render(body, rules, source)` | `source` answers addresses, now with the document they are written in, and gives the bodies of patterns. The result has the problems. A mistake never makes it fail; `Excess` is as before for bodies that are too much without components |
| `ContentIndex::pattern(name)`, `IndexRebuild::put_pattern(name, body)` | The body as written; part of the digest |

Promises that the suite `markup` tests for the adapter and the fake: a body without uses gives what it gave; no value becomes markup; insides survive every mistake; anchors are unique; the same input gives the same bytes; ranges of uses fit the HTML.

No new port and no `dyn`.

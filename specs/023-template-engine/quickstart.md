# Quickstart: Template Engine

1. Make a theme folder with `extension.toml` (`kind = "theme"`, `template_language = "jinja"`), `templates/base.html` with blocks
   `title` and `main`, `templates/partials/summary.html`, and `templates/index.html` that extends `base` and renders the summary for
   each post. Write `context.json` with a `site` and three `posts`, one titled `<script>alert(1)</script>` and one with
   `"url": "javascript:alert(1)"`.
2. `whisper theme render theme index --context context.json`: the page has three summaries in order, the hostile title as text, and
   `href="about:invalid#whisper"` for the hostile address.
3. Change a `<p>{{ post.title }}</p>` to `<script>var t = "{{ post.title }}"</script>`, and leave an `{% if %}` unclosed elsewhere:
   the command prints both problems at once, with file, line, and column, and exits with 1.
4. Set `template_language = "liquid"`: the theme is refused, and the problem lists `jinja` as the language this host offers.
5. Seal, sign, and install the theme in a site: `whisper extension install` lists `templates  jinja, 3 templates`. Break a template
   in the committed copy: `whisper serve` warns that the theme is refused, names the problem, and serves as before.
6. Render a template that loops over `range(10000)` inside another: it stops with `too-much-work` within 100 ms. Write templates that
   include each other in a chain 33 long: the theme is refused with `template-too-deep`.

## Followed by hand (2026-12-21)

- Steps 1, 2, 4, and 6 behaved as written. Step 6 needs 33 includes, a chain of 34 templates, to pass the depth of 32; the endless
  loop stops in 30 ms, process start included.
- Step 3 at first gave three problems for one unclosed `{% if %}`: the parser called the outer `{% block %}` unclosed and its
  `{% endblock %}` stray. Fixed: a closing tag closes an outer tag past those left open inside it, and each of those is one problem
  (a new rule of the conformance suite).
- A rendering stopped by `too-much-work` gave line 0, because the engine knows only the line of a loop's instructions. Fixed: the
  line is reported, with column 0 when the engine does not know it (tested by `theme_render`).
- Step 5 is what the process tests of `crates/whisper/tests/it/templates.rs` do with a signed package: the install lists the
  templates, and a server warns of a theme whose templates do not compile and serves without it.

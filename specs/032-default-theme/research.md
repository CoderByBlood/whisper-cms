# Research: Default Theme and Template Hierarchy

Facts about the code were read on 2026-12-25 at `1b94d43`. Measurements were made on the same day, on macOS (arm64) and in Linux (arm64, Node.js 24).

## R1. Where the front page setting is, and what it means

**Decision**: a table `[front_page]` in `site.toml` with `page` and `posts`, each the path of a page below `content/pages/` as other settings write it. It is kept beside `search` and `feeds` in `Permalinks`, so the build record of the index has it and a changed setting builds the index again (schema 13).

Whether the setting has an effect depends on the moment:

| Front page | Posts page | Home address | The posts page's address |
| ---------- | ---------- | ------------ | ------------------------ |
| not named | – | latest posts | – |
| visible | not named, or hidden | the page | not found, as for any hidden page |
| visible | visible | the page | latest posts |
| hidden | any | latest posts | what that page itself says |

The last row is FR-013: with a hidden front page neither name counts. An item only ever becomes visible as time passes within one commit, so each site changes from the last row to another at most once.

**Rationale**: one place answers for every theme and for the built-in pages. The index does not change with the moment.

**Alternatives**: `front_page = true` in the page's file (two pages could claim it, and only an administrator should decide); `[site]` (its keys describe the site; two related keys deserve a table).

## R2. How addresses learn of it

**Decision**: the index keeps storing the pages at their own addresses and the posts' listing at the home address. `Visitors` finds once for its moment what is in force, and gives `Addresses` that know it. All ten uses in `application` that ask the build record for addresses ask `Visitors` instead. So:

- A request for the front page's own address finds the item, whose address is now the home address: a permanent redirect, by the rule that exists for other spellings.
- `/page/2/` of a former home listing leads to `/<posts page>/page/2/`, by the rule for former holders.
- The archives of dates stay at the top, wherever the listing is.
- The posts' feed stays at `/feed/`. `/<posts page>/feed/` leads there.
- The history records the posts' listing of each earlier commit at the address that this commit's setting gave it.

A site that names no front page makes no additional read.

The home address and the posts page's address are found also without visible posts. This resolves TD-28.

**Stored HTML**: a rebuild writes links with both names in force. The moment from which the HTML is right is then also not before the front page appears, for items that link to it. Before that, the body is rendered for the request, as for other links to hidden items.

**Alternatives**: store the effective addresses in the index (wrong until the front page appears).

## R3. What a theme is told

**Decision**: the kind of the page is `page` for a static front page and `home` for the posts' listing, wherever it is. So a theme of today shows both with what it has (FR-015). New facts, present only where they are true: `found.front`, and on the posts page `found.posts_page` with its title and, on the first page, its body.

**Alternatives**: a new kind `front-page` (themes of today have no route for it, and would fall back).

## R4. Who chooses the template

**Decision**: the host. A handler may answer `"hierarchy": true` instead of `"template": "…"`. `domain::theme::hierarchy` makes the names from what was found, and the host takes the first that is among the theme's compiled templates. Nothing is read, and a name that no template has is only a failed comparison.

The manifest has `[templates]` with `hierarchy = true`, from the project's settings. So a check knows that the theme uses the hierarchy without running it. An answer that asks for the hierarchy without it is refused.

**Rationale**: both languages and future ones share one implementation (FR-018). The theme needs no list of its own templates. It is at most seven lookups in a map, or one for each level more for a term below others.

**Alternatives**: in the SDKs (twice the code, and the module would need the list of templates); always by the host, without a handler (a theme could not add values or choose otherwise, FR-017).

## R5. Slugs that no file name can have

A template's name has only ASCII letters, digits, `.`, `-`, and `_`, so that a package is the same on every platform. Slugs may be of any script.

**Decision**: a slug with other letters is written as domain names write them: `xn--` and Punycode, such as `category-xn--segeln-fr-anfnger-…`. A name longer than a template's may be is not tried. `whisper theme names` prints the names for an address, and the development headers show them, so nobody computes one.

`idna` has the function. It is in the lock file already, through `url`, which `domain` uses.

**Alternatives**: file names in Unicode (macOS and Windows compose and compare them differently; it would weaken a rule of packages); no template for such slugs (half of the world's authors would lose the feature).

## R6. Terms below others

**Decision**: the whole path comes first, as folders: `category-guides/boats`, then `category-boats`. A path of more than seven levels has only the second. This makes the edge case of the spec exact; the table did not show it (Spec Changes).

**Alternatives**: `category-guides--boats` (`xn--` has two hyphens as well, so two terms could share a name).

Two items can share a name, such as type `a` with slug `b-c`, and type `a-b` with slug `c`. The template then fits both, as in WordPress. The guide says so.

## R7. Templates that an editor chooses

**Decision**: the manifest lists them: `[templates.offers.<template>]` with `name` and `kinds`. An item's file names one with `template = "wide"`. The index keeps it with the item. While a request is answered, a choice counts only if the theme offers that template for this kind; else the names of the table go on.

**Alternatives**: a comment in the template, as WordPress has it (the comments of the template language are not kept, and a manifest is checked by schema).

## R8. Neighbours, pages below, and listings

**Decision**: three new questions among the lookups, which a theme asks only when it needs them:

| Question | Gives | Cost |
| -------- | ----- | ---- |
| `{"around": address}` | the visible posts, or items of a dated type, before and after it | two steps in the list by date, whatever its length |
| `{"items": "page", "below": address}` | the pages directly below a page; `"/"` for those at the top | the list of children |
| `{"listings": true}` | name and address of the listing of posts and of each declared type that visitors see | one look for each type |

"Before and after" follows the order of listings: by date, then by path. *Sticky* does not count.

**Rationale**: facts on every page would slow sites with other themes (SC-010).

`found.first` and `found.last` join `previous` and `next`. They need only the number of pages, which is there.

## R9. Every item reached by links (SC-007)

There are no menus until feature 34. **Decision**: the footer links the listings and the first 20 pages at the top; a page links those directly below it, at most 100; an item links its terms, author, and neighbours.

**Limit**: from the 21st top page on, pages are found by the search and by links in content only (TD-61). The test site is within it.

## R10. One source for the theme and the starter

**Decision**: the starter is the only source. `cargo xtask default-theme build` makes the theme from it, with its own name and publisher, and writes the package to `crates/whisper/default-theme/`, which the binary holds. Nobody can change one without the other (FR-029).

**The package is built from the AssemblyScript starter.** Measured: the module of `theme-parity` has the same bytes on macOS with Node.js 25 and on Linux with Node.js 24, 43,825 of them. A Rust module differs between platforms (TD-52), so nobody could check it against its source, and the ones in the fixtures have 169 to 278 KB.

**Alternatives**: build the package in `build.rs` (everybody who builds WhisperCMS would need Node.js, and it could not be signed).

## R11. The signature

**Decision**: beside the package is `publisher.pub`. The project's owner signs the list of files with `ssh-keygen -Y sign`, as every publisher does. Until the feature is ready, a throwaway key does; its private half is never committed. The last task before the pull request is that the owner signs and puts their public key there. It cannot be done by anybody else.

**What the merge gates check**:

1. The signature holds for the key in `publisher.pub`.
2. Every file but the module and the signature is what the starter gives.
3. The module shows the same pages, byte for byte, as one built now from each starter.

Point 3 compares pages and not modules. Otherwise each change of the SDK would need a new signature, although nothing changes for a site. A changed template, style, or manifest does need one: that is what a signature is for.

**Alternatives**: a signing key in CI (whoever controls CI could sign; jobs have no secrets today); no signature for the project's own theme (IX.1 and IX.10 forbid it).

## R12. A new site

**Decision**: `whisper init` installs the package as `whisper extension install` would, with `theme` in `site.toml` and two files of their own in `policy/`: `whispercms-publisher.toml` and `whispercms-grants.toml`. The policy may be split across files. `--no-theme` leaves all out. All or nothing, as today.

This replaces a part of AD-075, that no command adds a publisher. What stays: trust is a line in a commit that the owner signs, and a server trusts nobody by itself.

## R13. A site that exists

**Decision**: `whisper theme add` in a working copy.

- The package: absent → installed; the same → unchanged; intact and older → replaced; changed, or newer than that of `whisper` → refused, with nothing written. *Intact* means that signature and list hold with the key that the site trusts.
- Trust and grants: only what is missing is added, in the two files. If the site knows `whispercms` with another key, the command refuses.
- `site.toml`: if it names no theme, one line is added after `[site]`. The result is read again and must equal the old configuration with the theme, else nothing is written and the line is shown. If another theme is named, it stays, and the command shows the line that changes it.

It writes everything or nothing. No crate for editing TOML is needed for one line.

**Alternatives**: `whisper extension install --default` (installing never touches trust, and should not begin to).

## R14. Checks of accessibility by machine

**Decision** (the user's, 2026-12-25: Chromium only, on macOS and Linux and in CI, and never fetched again for each run or feature):

A guardrail of its own, `cargo xtask check --only accessibility`, lets Chromium without a window open every page of the test site in frames, at 320 and 1,280 pixels, in light and in dark, and runs `axe-core` with the rules of WCAG 2.0, 2.1, and 2.2, A and AA. It also fails when a page is wider than its frame. The result is read from `--dump-dom`, so no driver is needed. Chromium is stopped after 60 seconds.

**Where it runs**: with the fast local checks before each push, on macOS and Linux. On Windows it is not applicable. In CI the present `guardrails` job runs it on Linux, as part of the required `check (linux)`, with the same build of Chromium that `xtask` names, whatever browser the machine has. No job is added. The macOS job leaves it out: machines for it are few, and the page is laid out by the same build.

**One download**: `xtask` names one build of Chromium with the SHA-256 of each archive. The first run fetches it, checks it, and unpacks it to the user's cache folder: `~/Library/Caches/whispercms-dev/chromium/<build>/` on macOS, `$XDG_CACHE_HOME` or `~/.cache` with the same rest on Linux. That is outside the repository and `target/`, so `cargo clean`, other branches, and later features keep it. Only a change of the build in `xtask` fetches another. CI keeps the folder in its build cache, by the number of the build. It is not installed, and changes no other browser.

| System | Chromium | Trial with samples |
| ------ | -------- | ------------------ |
| macOS, ARM | Build 1782365 (162), 191 MB to fetch, 385 MB unpacked | 56 views in 1.8 seconds; both planted faults found in all four views of the page |
| macOS, Intel | The same build exists | Not tried |
| Linux, Intel | The same build exists | Not tried |
| Linux, ARM | The project publishes none. `WHISPER_CHROMIUM` names an installed one | Debian's 156: 56 views in 1.6 seconds, the same faults. For the container of this machine it is kept in a saved image |

It needs `--virtual-time-budget`, else it writes the page before the checker is done. As root, as in containers, it needs `--no-sandbox`. The Linux machines of CI may need it too, as Ubuntu 24.04 limits what Chromium's own sandbox uses; that is not tried yet. It is given only where it is needed, and it opens only pages of the test site. Without Chromium, on a system that has none to fetch, the guardrail **fails** and says what to install.

- `axe-core` 4.14.1: MPL-2.0, no dependencies, only for this check, pinned in the `package.json` of the fixtures. It is in no product.

**What is also checked** without a browser, in the `tests` gate on every platform: contrast in both modes and with more contrast, calculated from the style's colours; alternative texts, order of headings, names of links and fields, landmarks, and the page's language, read from the HTML.

Reading order, meaning of texts, and use with a keyboard and a screen reader need people; the guide lists them (FR-026).

**Alternatives**: the browser that a machine has (Brave wrote nothing even for a page of one line, for an unknown reason, and each person would test with another version); own checker in Rust (would have to lay out pages).

## R15. Same bytes in both languages

**Decision**: the handler does little: it asks the lookups that the kind needs and answers with the hierarchy. What is seen is in the templates, which both starters share. The test compares every page of the test site.

## R16. The theme's own words

**Decision**: one template, `parts/words.html`, holds every word as a block of `{% if word == "…" %}`. Others include it with the word's name. Where the site's language is not English, it writes `<span lang="en">` around them. In attributes, where no element can stand, visible text is used instead of `aria-label`.

**Alternatives**: a table in the handler (twice, once for each language).

## R17. Speed and size

The handler of a post makes three lookups more than the starter of today. Measured first in implementation, before the theme is finished: p95 with 50 visitors on 10,000 posts (SC-002), and the benchmarks of sites without it (SC-010). If a target is missed, the code changes, not the target.

The accessibility check adds to the Linux `guardrails` job the time to fetch Chromium once, to build `whisper` if that job has not, and seconds for the check. It is measured in the first CI run; if the job becomes the slowest, the check is made faster. The comparison of both languages builds two modules, as `theme_parity` does today. No limit and no arrangement of the tests changes.

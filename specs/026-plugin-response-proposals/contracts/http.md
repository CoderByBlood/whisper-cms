# Contract: Answers with Proposals

| Asked for | Proposals that apply |
|-----------|----------------------|
| a page of the active theme | header, insertion; since features 34 and 35 also entries of menus and widgets |
| a feed, of the active theme or built in, on a site with an active theme (since feature 31) | header, insertion in the places of feeds, status, redirect |
| content, nothing, or an address of the theme's own | status, redirect |
| a redirect of the site, media, an asset, health, a refused request | none |
| a built-in page | none |

- **Status**: the theme's page for *not found* with the proposed status. If the theme fails to make it, the visitor gets the built-in page of what they asked for.
- **Redirect**: 302, or 301 when permanent, with the caching of the site's other redirects. It is followed also while the theme is failing, since no page is needed. A redirect that the theme itself answers with keeps its status: proposals of a status are then in conflict.
- **Headers**: added after the theme's. `content-security-policy`, `link`, and `vary` are sent beside those that are there. `cache-control` takes the place of `no-cache` when the theme set none. Any other that is there stays, and the proposal is in conflict. An answer 304 repeats the headers that it repeats for a theme.
- **Insertions**: at their place, in the plugins' order; all other bytes are the theme's.
- **`ETag`, `Content-Length`, and 304**: of the page as it is sent. `HEAD` has the headers of `GET`.

## Development mode

On every answer that the active theme or a detour gives, its own redirects and 304 included:

```text
X-Whisper-Route: post
X-Whisper-Template: post used
X-Whisper-Template-Theme: acme/plain
X-Whisper-Handlers: acme/seo request.received completed 0.4ms, beta/ads response.answering failed 0.2ms
X-Whisper-Proposals: acme/seo meta head-end applied, acme/seo header x-robots-tag conflict, beta/x status discarded
```

- Decisions: `applied`, `discarded` (by the theme), `conflict`, `no-place`, `not-here` (its condition), `too-large`, `no-theme`.
- An entry has the plugin, the kind, the name of a header or the place of an insertion, and the decision.
- Refused proposals come last, as `refused:` and the name of the reason, with `3x` after it when there were three.
- `X-Whisper-Template` (since feature 32) has the names that were tried when WhisperCMS chose the template, and `X-Whisper-Template-Theme` (since feature 33) the theme that the template is from.
- A header with nothing to say is left out.
- Each header has at most 4,096 bytes; what does not fit is `+N more`.
- No value of a header, HTML, address, or query is in them. Without the mode, none of these headers is ever sent.

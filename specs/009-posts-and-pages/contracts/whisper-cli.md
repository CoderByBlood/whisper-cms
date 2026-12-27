# Contract: `whisper validate`

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Extends specs/004-site-configuration/contracts/whisper-cli.md. Options do not change.

Order: configuration, policy, content. Invalid configuration stops the check, as before. Policy and
content problems are reported in one run. Authors are checked only when the policy is valid.

## Valid

```text
checked /sites/blog/repository/site.toml
checked /sites/blog/repository/policy/identities.toml
…
checked 12 posts and 3 pages
configuration is valid
fingerprint sha256:…
policy fingerprint sha256:…
```

Exit 0. JSON (format 1) gains `"content": {"posts": 12, "pages": 3}`, which is `null` when anything
is invalid and absent from `whisper policy validate`.

## Invalid

Problems look as they do for configuration, on standard error:

```text
error[unknown-setting]: unknown field `auther`
  --> /sites/blog/repository/content/posts/hello.md:3:1
  = expected: one of `title`, `slug`, `status`, `author`, …
  = help: did you mean `author`?
error: content is invalid (1 problem in 1 file)
```

The last line names what is invalid: `policy`, `content`, or `policy and content`. Exit 78. Valid
content files are never listed.

## New problem codes

| Code | Meaning | Help |
| ---- | ------- | ---- |
| `missing-front-matter` | No front matter at the start, or it is never closed | how it starts and ends |
| `field-of-other-kind` | `sticky` on a page or `parent` on a post | which kind it belongs to |
| `duplicate-slug` | Two posts, or two pages with one parent, share a slug | the other file |
| `duplicate-path` | Two paths differ only in case or composed form | the other file |
| `unknown-author` | The author is not an admin in the policy | the closest admin |
| `unknown-parent` | No such page, or it is a post | the closest page |
| `page-cycle` | The page is its own ancestor | the loop |
| `page-too-deep` | More than 10 levels | the limit |

Existing codes keep their names and meanings: `syntax`, `not-utf8`, `byte-order-mark`, `too-large`,
`is-link`, `unreadable`, `unknown-setting`, `missing-setting`, `wrong-type`, `invalid-value`,
`unexpected-file`.

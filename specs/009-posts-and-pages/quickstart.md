# Quickstart: posts and pages

Runs the feature end to end on one machine. Expected outputs are in
[contracts/whisper-cli.md](contracts/whisper-cli.md).

## 1. Setup

```sh
cargo build --release -p whisper && export PATH="$PWD/target/release:$PATH"
work=$(mktemp -d)
whisper init "$work/site" --admin ana --settings "$work/settings.toml"
repo="$work/site/repository"
check() { whisper validate --settings "$work/settings.toml"; echo "exit $?"; }
check                                             # checked 0 posts and 0 pages, exit 0
```

## 2. A post and two pages

```sh
mkdir -p "$repo/content/posts" "$repo/content/pages"
printf '+++\ntitle = "Hello"\nauthor = "ana"\nstatus = "published"\ndate = 2026-12-17T08:30:00Z\n+++\nHi.\n' \
  > "$repo/content/posts/hello.md"
printf -- '---\ntitle: About\nauthor: ana\n---\n' > "$repo/content/pages/about.md"
printf -- '---\ntitle: Team\nauthor: ana\nparent: about\n---\n' > "$repo/content/pages/team.md"
check                                             # checked 1 post and 2 pages, exit 0
```

## 3. One defect at a time

Each change is reported with its line and a fix, and exits 78. Undo it before the next.

| Change | Code |
| ------ | ---- |
| `auther` instead of `author` in `hello.md` | `unknown-setting` (and `missing-setting`) |
| remove `date` from `hello.md` | `missing-setting` |
| `author: anna` in `about.md` | `unknown-author`, suggesting `ana` |
| `title: 2026` in `about.md` | `wrong-type`, suggesting quotes |
| `parent: abuot` in `team.md` | `unknown-parent`, suggesting `about` |
| `parent: team` in `about.md` | `page-cycle`, on both pages |
| `sticky: true` in `about.md` | `field-of-other-kind` |
| delete the closing `---` of `team.md` | `missing-front-matter` |

## 4. Independent problems together

Break the policy (`schema = 2` in `policy/roles.toml`) and misspell a field in `hello.md`: both are
reported in one run, and the last line says `policy and content`.

## 5. JSON and continuous integration

```sh
whisper validate --site "$repo" --format json            # "content": {"posts": 1, "pages": 2}
```

# Contributing to WhisperCMS

:balloon: Thanks for your help improving the project! We are so happy to have
you!

There are opportunities to contribute to WhisperCMS at any level. It doesn't
matter if you are just getting started with Rust or are the most weathered
expert, we can use your help.

**No contribution is too small and all contributions are valued.**

This guide will help you get started. **Do not let this guide intimidate you**.
It should be considered a map to help you navigate the process.

## Conduct

The WhisperCMS project adheres to the [Rust Code of Conduct][coc]. This
describes the _minimum_ behavior expected from all contributors. Instances of
violations of the Code of Conduct can be reported by contacting the project team
at [moderation@whispercms.com](mailto:moderation@whispercms.com).

[coc]: https://github.com/rust-lang/rust/blob/master/CODE_OF_CONDUCT.md

## Contributing in Issues

For any issue, there are fundamentally three ways an individual can contribute:

1. By opening the issue for discussion: For instance, if you believe that you
   have discovered a bug in WhisperCMS, creating a new issue in [the whisper-cms
   issue tracker][issue] is the way to report it.

2. By helping to triage the issue: This can be done by providing supporting
   details (a test case that demonstrates a bug), providing suggestions on how
   to address the issue, or ensuring that the issue is tagged correctly.

3. By helping to resolve the issue: Typically this is done either in the form of
   demonstrating that the issue reported is not a problem after all, or more
   often, by opening a Pull Request that changes some bit of something in
   WhisperCMS in a concrete and reviewable manner.

[issue]: https://github.com/CoderByBlood/whisper-cms/issues

**Anybody can participate in any stage of contribution**. We urge you to
participate in the discussion around bugs and participate in reviewing PRs.

### Asking for General Help

If you have reviewed existing documentation and still have questions or are
having problems, you can [open an issue] asking for help.

In exchange for receiving help, we ask that you contribute back a documentation
PR that helps others avoid the problems that you encountered.

[open an issue]: https://github.com/CoderByBlood/whisper-cms/issues/new

### Submitting a Bug Report

When opening a new issue in the WhisperCMS issue tracker, you will be presented
with a basic template that should be filled in. If you believe that you have
uncovered a bug, please fill out this form, following the template to the best
of your ability. Do not worry if you cannot answer every detail, just fill in
what you can.

The two most important pieces of information we need in order to properly
evaluate the report is a description of the behavior you are seeing and a simple
test case we can use to recreate the problem on our own. If we cannot recreate
the issue, it becomes impossible for us to fix.

In order to rule out the possibility of bugs introduced by user land code, test
cases should be limited, as much as possible, to using only WhisperCMS APIs.

See [How to create a Minimal, Complete, and Verifiable example][mcve].

[mcve]: https://stackoverflow.com/help/mcve

### Triaging a Bug Report

Once an issue has been opened, it is not uncommon for there to be discussion
around it. Some contributors may have differing opinions about the issue,
including whether the behavior being seen is a bug or a feature. This discussion
is part of the process and should be kept focused, helpful, and professional.

Short, clipped responses—that provide neither additional context nor supporting
detail—are not helpful or professional. To many, such responses are simply
annoying and unfriendly.

Contributors are encouraged to help one another make forward progress as much as
possible, empowering one another to solve issues collaboratively. If you choose
to comment on an issue that you feel either is not a problem that needs to be
fixed, or if you encounter information in an issue that you feel is incorrect,
explain why you feel that way with additional supporting context, and be willing
to be convinced that you may be wrong. By doing so, we can often reach the
correct outcome much faster.

### Resolving a Bug Report

In the majority of cases, issues are resolved by opening a Pull Request. The
process for opening and reviewing a Pull Request is similar to that of opening
and triaging issues, but carries with it a necessary review and approval
workflow that ensures that the proposed changes meet the minimal quality and
functional guidelines of the WhisperCMS project.

## Pull Requests

Pull Requests are the way concrete changes are made to the code, documentation,
and dependencies in the WhisperCMS repository.

Even tiny pull requests (e.g., one character pull request fixing a typo in API
documentation) are greatly appreciated. Before making a large change, it is
usually a good idea to first open an issue describing the change to solicit
feedback and guidance. This will increase the likelihood of the PR getting
merged.

### Spec-driven development

WhisperCMS is built with spec-driven development using
[GitHub Spec Kit](https://github.com/github/spec-kit). Code changes follow this
path:

1. Read the [constitution](.specify/memory/constitution.md). It is binding, and
   every pull request is checked against it.
2. Pick the next feature from [`docs/features.md`](docs/features.md), or open an
   issue to propose a new one.
3. Write the specification, plan, and tasks under `specs/NNN-feature-name/`
   with the `/speckit-*` commands described in the [README](README.md).
4. Implement the tasks. Contract tests are always required, and coverage must
   stay at 100 %.
5. Run `cargo xtask check` (see [Running the local check](#running-the-local-check))
   until every guardrail passes.
6. Open a pull request. The default template lists the merge gates it must
   pass.

Code without a specification, plan, and tasks is not merged. Documentation
fixes, defect fixes against an existing specification, and chores don't need a
new specification.

### Running the local check

One command runs every guardrail the constitution requires, the same way CI
does:

```sh
cargo xtask check
```

It reports each guardrail as `PASS`, `FAIL`, or `N/A`, keeps going after a
failure so you see every problem at once, and exits with status 1 if anything
failed. Run a subset with `--only`, for example
`cargo xtask check --only fmt clippy`, or leave some out with `--except`, for
example `cargo xtask check --except performance`. The guardrails and the tools behind them
are listed in [`docs/contributing/engineering-standards.md`](docs/contributing/engineering-standards.md).

Before the first run, install the tools:

1. [rustup](https://rustup.rs/). The repository's `rust-toolchain.toml` selects
   the pinned Rust release, with `rustfmt`, `clippy`, `llvm-tools-preview`, and
   the Android and iOS targets the guardrails `mobile-android` and `mobile-ios`
   build for, the first time you build.
2. The guardrail tools:

   ```sh
   cargo install --locked cargo-nextest cargo-llvm-cov cargo-deny cargo-audit
   ```

The check tells you if a tool is missing or too old, with the command that
installs it. The `deny` and `audit` guardrails download the RustSec advisory
database, so they need a network connection.

### Errors, logging, and metrics

Every crate follows the conventions in
[`docs/contributing/observability.md`](docs/contributing/observability.md): typed errors with
`thiserror`, spans and events with `tracing`, metrics declared in the catalogue
and recorded through the `Metrics` port, and `Sensitive` for secrets. Library
code never prints; the `source-rules` guardrail checks this.

### Configuration

A site has two layers of configuration: `site.toml` in the site repository, and the
local instance settings file on each machine. Their schemas, locations, precedence,
and problem codes are in [`docs/guide/configuration.md`](docs/guide/configuration.md), and a test
keeps its tables in step with the schemas in
`crates/application/src/configuration/schema.rs`. To try them, run
`whisper init <dir> --admin <name>` and then `whisper validate`.

### Policy

Every privileged action is allowed only by the site's policy: the roles and identities in
`policy/*.toml` in the site repository, and optional Cedar policies in `policy/*.cedar`. The
files, the action catalogue, the default roles, and the problem codes are in
[`docs/guide/policy.md`](docs/guide/policy.md), and a test keeps its tables in step with
`crates/application/src/policy/schema.rs` and the action catalogue in `domain`. Only
`adapter-policy` uses Cedar. To try it, run `whisper policy validate`.

### Commit signers

`whisper pull` takes only commits an admin signed with an SSH key and may make under the policy's
signers files. Only `adapter-signing` verifies signatures; `application` decides what is accepted.
Tests sign commits with `testkit::git::Signer`, which needs no `ssh-keygen` and no keys of yours.

### Secrets

Each instance keeps its credentials in an encrypted secrets store, `secrets/store` in its site
directory, never in Git. Only `adapter-secrets` encrypts or reaches a credential store, and only
trusted core components read values. The store, the key sources, the commands, and the exit
statuses are in [`docs/guide/secrets.md`](docs/guide/secrets.md). To try it, run
`whisper secret set <name>`, `whisper secret list`, `whisper secret remove <name>`,
`whisper secret rekey`, and `whisper secret new-key <path>`.

The platform-key tests in `adapter-secrets` use your machine's real credential store, and
remove every entry they create:

- **macOS:** your login Keychain. It must be unlocked, which it is in a normal session.
- **Windows:** Credential Manager; nothing to set up.
- **Linux:** a running Secret Service, such as GNOME Keyring or KWallet, which a desktop session
  provides. Without a desktop session, run the check in a D-Bus session with an unlocked GNOME
  Keyring, as CI does:

  ```sh
  dbus-run-session -- sh -c \
    'printf whisper | gnome-keyring-daemon --unlock --components=secrets > /dev/null && cargo xtask check'
  ```

  The password is a throwaway, but it must not be empty: with an empty one the daemon creates no
  login keyring, so there is no default collection and the platform-key tests fail. Without a
  Secret Service the platform-key tests fail and coverage stays below 100 %.

### Continuous integration

Every pull request runs six required checks, and `main` accepts a pull request
only when all of them pass:

- `check (linux)`, `check (macos)`, and `check (windows)` run
  `cargo xtask check --except performance benchmarks` on a fresh checkout of each platform, with the
  tests in parts on several machines at once: look for the job `<platform> / tests <part>` or
  `<platform> / guardrails` that failed. A failure shows the same report you get
  locally, so reproduce it with `cargo xtask check`, or with
  `cargo xtask check --only <guardrail>` for the guardrail that failed. A failure
  on another platform than yours is usually a path or line-ending difference.
- `performance (linux)` runs the functional and performance tests that need a release build. Reproduce a failure with
  `cargo xtask check --only performance`. CI does not run them on macOS or Windows: run the
  same command there when a change could affect memory on that platform.
- `benchmarks (linux)` compares what each benchmark costs with the commit your branch
  started from, and fails when one takes over 5 % more instructions. Reproduce it on
  Linux, or in a Linux container, with `cargo xtask check --only benchmarks`; it needs
  Valgrind (`sudo apt-get install valgrind`) and a local `origin/main`. Make the code
  cheaper, or, if the rise is worth it, add the entry the report suggests to
  `benchmark-explanations.toml` with your reason. On any platform,
  `cargo xtask benchmarks` shows how long each benchmark takes.
- `coverage` merges the coverage of the three platforms and requires 100 % of
  lines, regions, and functions. It lists each uncovered `path:line:column`.
  Reproduce it locally with
  `cargo xtask coverage export --output cov.json && cargo xtask coverage merge cov.json`
  after a `cargo xtask check`. It also fails whenever a `check` job failed.

Pushing again to a pull request cancels the checks still running for the older
commit.

After every merge, the reference tests check clock time on a small server. They hold up no pull
request; what fails is kept in one issue, labelled `scheduled-reference`, and nothing is released
while it is open.

Two scheduled jobs watch `main`: a daily dependency audit and weekly mutation
testing, which changes a quarter of the code on purpose, one small change at a
time, and lists the changes that no test notices. The audit keeps one issue,
labelled `scheduled-audit`, and each quarter one, labelled
`scheduled-mutants-1` to `-4`, open while it finds something. A maintainer can start them
from the repository's Actions tab (**Scheduled** → **Run workflow**), or preview
the audit locally with `cargo xtask scheduled audit --dry-run`. A quarter takes
many hours on one machine, so try a sample of it:
`cargo xtask mutants --quarter 1 --part 1/500` (this needs
`cargo install --locked cargo-mutants`) leaves its results in
`mutants.out.parts/`.

The required checks are listed in `.github/required-checks.toml`. After changing
that file, a maintainer with administrator rights applies it with
`cargo xtask required-checks apply`; `--dry-run` shows the ruleset it would
write, and `cargo xtask required-checks show` compares the file with GitHub.

## I need a feature

Feature requests from anyone are definitely welcome! Open an issue describing
what you need and why. Accepted requests are added to
[`docs/features.md`](docs/features.md) and specified before they are built.

## I want to support

Awesome! The best way to support us is to recommend it to your
classmates/colleagues/friends, write blog posts and tutorials on WhisperCMS
projects and help out other users in the community. It is difficult enough to
keep an open source afloat, so every little help matters, especially if it can
directly/indirectly lighten the core team's mental load.

## I want to join

We are always looking for long-term contributors. If you want to commit
longer-term to WhisperCMS's open source effort, definitely talk with us! There
may be various forms of "grant" to compensate for your devotion. Although at
this stage we are not resourceful enough to offer a stable stream of income to
contributors.

## I want to sponsor

If you don't have time to contribute but would like to support the organization,
a financial contribution via
[GitHub sponsor](https://github.com/sponsors/CoderByBlood) is a great way to
support us.

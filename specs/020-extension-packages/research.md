# Research: Extension Packages and Manifests

Measured on 2026-12-20 on the development machine (macOS, release build) unless it says otherwise. CI measures again.

## R1. Where each part belongs

**Decision**: The checks are a use case in `application::extensions`, over ports. Values and rules are in `domain::extension`. One new crate, `adapter-wasm`, reads
WebAssembly. Existing adapters do the rest: `adapter-config` reads and seals package folders, `adapter-signing` verifies signatures, `adapter-git` places packages in
the working copy.

**Rationale**: The same checks run in `validate`, `install`, `serve`, and later in admin clients (52, 78), which have no extension host. So they cannot live in the
host of feature 21, as arc42 5.5 has it today; the host will be given only extensions that passed. The working copy is `adapter-git`'s business already: it writes
it, records interrupted updates, and has a private folder under `.git`.

**Alternatives**: everything in one `adapter-extensions` (would duplicate the working-copy writer, and put rules in an adapter); `wasmparser` in `application` (a parser
of untrusted binary belongs outside the core, Principle I).

## R2. Manifest format

**Decision**: TOML, in `extension.toml`, read by the existing `ConfigurationFiles::parse` and walked against a schema like `site.toml`, so positions, "did you mean", and limits on
problems come with it. `docs/guide/extensions.md` describes every setting; a test compares its table with the schema, as for policy.

**Alternatives**: JSON (no comments, a second parser); a custom section in the module (not readable, and templates have no place in it).

## R3. The list of files and what is signed

**Decision**: `files.sha256`, in the format of `sha256sum`: for each file 64 lowercase hexadecimal digits, two spaces, its path, and a line feed, in byte order of the paths.
There is exactly one valid list for given files; any other text is refused. The SHA-256 of the list is the *package fingerprint*. The publisher signs the list with

```text
ssh-keygen -Y sign -f <key> -n whispercms-extension <folder>/files.sha256
```

which writes `files.sha256.sig`.

**Rationale**: Anyone can check the list with standard tools (`shasum -a 256 -c`). Signing a list instead of an archive gives an error that names the file (FR-002). Debian, Grafana,
and Terraform sign lists of digests in the same way. The namespace is part of what is signed, so a commit signature (`git`) never counts here, and the reverse.

**Exactness**: an SSH signature is text around Base64, in which white space could change without harm. SC-001 permits no changed byte, so the file must equal what `ssh-keygen` writes.
Tried: for an Ed25519, a P-256, and a P-384 key, `ssh-key` writes back the same bytes that `ssh-keygen` 10.2 wrote, and of all changes of every byte by three patterns none was
accepted. The tests repeat this, on Windows with the `ssh-keygen` there. If that one ends lines differently, its form is accepted as a second exact form.

**Alternatives**: one signature for each file (slow, and cannot detect a removed file); Sigstore (needs a network and an identity provider); minisign (one more key format; the keys that sign commits
would not do).

## R4. Verifying for a purpose

**Decision**: `SignatureVerifier::verify` takes a `SignedContent`, `Commit` or `ExtensionPackage`. The adapter maps it to the namespace.

**Rationale**: One port, one place that knows SSH signatures, and a caller cannot forget to say what the signature is for.

## R5. Publishers in the policy

**Decision**: A new kind of policy file, `kind = "publishers"`, with `[publishers.<name>]` and `keys`. `PolicySet::with_publishers` checks that no two publishers have the same key. The policy fingerprint
includes publishers; that of a policy without any is unchanged. `whisper init` writes no such file.

**Rationale**: Like `signers`, it changes only by a signed commit whose author may change the policy. An admin's key may also be a publisher's, as the purposes are apart.

## R6. Reading WebAssembly

**Decision**: `wasmparser` 0.264 with the features `std`, `validate`, `features`, and `simd` only (without the last it refuses the vector instructions of WebAssembly 2.0). Accepted are core modules of WebAssembly 2.0. Components, and proposals after 2.0 (threads, garbage collection,
exceptions, 64-bit memory), are refused, a component with a message of its own.

**Rationale**: `wasmparser` is the parser below Wasmtime, maintained by the Bytecode Alliance, Apache-2.0, and adds one package to the tree. WebAssembly 2.0 is a finished standard that every engine runs, and what Rust
emits by default is in it. The set can be widened with a new host interface version; narrowing it would break packages. It is added to `banned-core-crates.toml`.

**For feature 21**: the engine chosen there must bring the same version of `wasmparser`, or a reviewed exception is needed.

## R7. A valid module can be an attack

**Finding**: Size alone bounds neither time nor memory.

| Valid module | Size | Plain check | With the limits below |
|--------------|------|-------------|------------------------|
| Ordinary code | 1 MB | 6 ms | 6 ms |
| Ordinary code | 16 MB | 55 ms | 55–115 ms |
| Branch tables to a block with 1,000 results | 13 MB | **35 s** | refused after 0.44 s |
| Calls of a function with 1,000 parameters in dead code | 12 MB | not measured | refused after 0.45 s |
| One million types | 13 MB | 0.34 s, **322 MB** | to be refused before they are read |
| 900,000 exports | 9 MB | 0.16 s, **170 MB** | to be refused before they are read |
| Deepest operand stack | 15 MB | 0.07 s, 101 MB | accepted |
| Every section at its limit, the rest the deepest stack | 16 MB | 99 MB; with 100,000 instead of 50,000: 123 MB | accepted |

**Decision**: Two limits besides the size, both counted, never timed, so that every machine decides alike (Principle XI):

- at most 10,000 types and 50,000 of anything else in one section, read from the section's head;
- at most 250 million units of work. An instruction counts 1; a branch, call, or block counts the most values any type of the module has, and a branch table that much for each of its targets. If the size of the code
  times that number is within the limit, as for nearly every module, nothing is counted.

A module beyond them is refused as too complex, like content that takes too long to render (feature 16).

## R8. Start time with 20 extensions

**Estimate** for each extension of 1 MB: reading from Git 4 to 6 ms and the signature below 0.1 ms (both assumed, not measured), SHA-256 0.3 ms and the module 6 ms (measured); about 220 ms for 20 one after another, too much for SC-005.

**Decision**: The port takes several modules at once, and the adapter checks them on at most four processors. `application` hands over at most 4 MB at a time, and a larger module alone, which bounds memory (R18). Expected: 110 to 150 ms. The timing test decides; if
CI's machine does not reach 200 ms, the plan comes back to the user.

## R9. One check for all callers

**Decision**: `check_package` does all checks and gives a `CheckedPackage` or every problem. Nothing else can make a `CheckedPackage`, so installing and loading cannot skip a check. It keeps the manifest and the list, not the
bytes. Whoever needs a file later asks `CheckedPackage::read`, which compares the digest again: so what is used is what was checked (FR-022), whether the source is a commit or a folder someone changes meanwhile.

Files are read one at a time, and only the manifest and the module are held. A check holds at most about 20 MB, plus what reading the module needs.

## R10. Names of files

**Decision**: Letters `A`–`Z` and `a`–`z`, digits, `.`, `-`, and `_`; no part begins or ends with `.`; none is a device name of Windows (`con`, `nul.txt`, …); at most 200 bytes and 8 levels. Two that differ only in capitals are refused. The publisher's and
the extension's name have to fit too, as they become folders.

**Rationale**: Every platform holds these names identically, they need no escaping in the list, and they cannot control a terminal. A name outside is shown escaped. Files that tools leave behind, such as `.DS_Store`, are refused with the advice to delete them.

## R11. Placing a package in the working copy

**Decision**: `adapter-git` writes the package to a private folder below `.git/whisper/`, then renames it to `extensions/<publisher>/<name>`. To replace one, the old folder is first renamed away, and renamed back if the second rename fails. A lock
that ends with the process keeps two installs apart.

**Not atomic in one instant**: no safe interface exchanges two folders at once on all three platforms. If the machine stops between the two renames, the old package is whole in the private folder. A record says so; the next `whisper extension install`
puts it back before anything else, and `whisper validate` reports it. This changes the wording of the spec (see plan.md).

**Alternatives**: exchanging folders by `renameat2`/`renamex_np` (not on Windows and not on every file system, so the above is needed anyway); a link to the current version (Git and Windows handle links differently).

## R12. Git must not alter or leave out files

**Decision**: An install makes sure that `extensions/.gitattributes` and `extensions/.gitignore` end with these lines, adding them at the end if they are missing:

```text
* -text -ident -filter !eol !working-tree-encoding
```
```text
!*
.*
!.gitattributes
!.gitignore
```

**Rationale**: Tried with `core.autocrlf=true`, a global ignore list with `dist/` and `*.sig`, and a `.gitattributes` above that sets `text`, a filter, `ident`, and UTF-16: `git add` took every file unchanged, and no `.DS_Store`. The last matching line wins in
both files, and the closer file over the one above. `-working-tree-encoding` would be an error; `!` is right. A file that is missing or changed all the same is found on load.

## R13. Finding installed packages

**Decision**: Folders `extensions/<publisher>/<name>`. Anything else there, except the two files above, is a problem for `whisper validate` and a warning on start. The folder must match the manifest. A site without `extensions/` costs one lookup.

## R14. The state fingerprint

**Decision**: One more line, `extensions`, over each loaded extension with its package fingerprint and each refused one with its reason, in name order. The fingerprints of all sites change once with this version, as they do with each version that answers differently.

## R15. Reports and exit statuses

**Decision**: Problems use the existing `Problem`, so they look as everywhere. Refusals that concern a file name it. Status 65 for a package that is refused, 66 for a folder that does not exist or cannot be read, 78 for a site whose policy is not valid, 73 when the working
copy cannot be written, 2 for wrong use.

`validate` checks trust only with `--site`. Looking for a site in the default place would make the result depend on the machine.

## R16. Versions

**Decision**: The crate `semver`, in `domain`: no dependencies, by a well-known author, in the lock file already. Ranges are written as in Cargo (`^1.2`, `>=1.2, <1.5`). Text longer than 128 bytes is refused before it is parsed. For an incompatible package, the message says that WhisperCMS is to
be updated if the range begins above the host interface, and otherwise the extension.

## R17. A million damaged packages

**Decision**: Two tests. A property test with 32 cases for each kind of damage runs with the ordinary tests (256 took longer than two minutes on Windows in CI). In the same way, the test of SC-001 changes every sixteenth byte of a package among the ordinary tests, and every byte among the timing tests. The million of SC-008 runs among the timing tests, in a release build on all processors, and measures memory. Both work on small packages in memory, with the real adapters.

## R18. Memory ceilings

| When | Ceiling | How it is kept |
|------|---------|----------------|
| Checking one package | 128 MB for the whole process | Size, counts, and work (R7); files are read one at a time (R9). Worst module measured: 99 MB |
| Checking all extensions at a start | 128 MB more than without extensions, however many | One check at a time, except modules of at most 4 MB together, on at most four processors |
| Idle server with 20 extensions | 50 MB, as today (P-03) | Only manifests and lists are kept, no file contents |
| A running extension | Not in this feature: nothing runs | Feature 21 limits each instance |

**Finding**: Modules checked side by side add up. Two hostile modules of 16 MB took 219 MB, four of 4 MB took 282 MB, and sixteen of 4 MB over 1 GB (all with 100,000 of each item). The first version of this plan, with 32 MB at a time on all
processors, would have had no useful ceiling. With the limits above, two of 2 MB took 78 MB, and one of 4 MB took 58 MB.

A module may declare a memory of up to 4 GB for itself. Checking it allocates none of that, so it is accepted here; feature 21 decides what an instance gets.

## R19. Measured

In a release build on an Apple M-series machine with macOS, 2026-12-20, by `crates/whisper/tests/it/extension_timing.rs`:

| What | Measured | Limit |
|------|----------|-------|
| Start with 1,000 posts, without extensions and with 20 of 1 MB (median of 9) | 48 ms and 109 ms | 200 ms more, 1 s in all |
| Start without extensions, the commit before this feature and now (median of 41, by turns) | 73.4 ms and 74.2 ms | no difference beyond the noise |
| Idle with 20 extensions of 1 MB | 37 MB | 50 MB |
| Start with 20 hostile extensions of 2, 4, and 15 MB, more than without | 71, 52, and 97 MB | 128 MB |
| The largest package, checked by `whisper extension validate` | 0.14 s, 121 MB | 2 s, 128 MB |
| A million damaged packages, each checked twice | 9 s, the slowest 8 ms, 22 MB | 1 s each, 128 MB |

**Finding**: With new working memory for each module, 20 hostile extensions of 15 MB took 409 MB more on macOS, although nothing was kept: its allocator holds on to large blocks that are given back, and did not use them again. The adapter therefore keeps
that memory from one module to the next, for at most four at once, and gives it back when the start is over.

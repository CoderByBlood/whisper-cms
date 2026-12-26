# Progress: 033. Child themes

Branch: `033-child-themes`

- [x] specify — 2026-12-25: spec written
- [x] clarify — 2026-12-25: 2 questions answered
- [x] spec approved by the user — 2026-12-25
- [x] plan — 2026-12-25: every row of the Constitution Check answered, no departure; 4 spec changes proposed
- [x] plan approved by the user — 2026-12-25: with its 4 spec changes
- [x] tasks — 2026-12-25: 70 tasks
- [x] analyze — 2026-12-25: 0 critical; 2 high fixed (tests that need a signed default theme, `themes::NotShown` without a task) and 3 lesser ones
- [x] implement — 2026-12-25: 70 of 70 tasks; the project's owner signed the default theme
- [x] gates verified — 2026-12-25, on macOS, after the signature: toolchain, fmt, clippy, doctests, tests, coverage, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri, accessibility; and the timing tests `random_inheritance_timing`, `child_theme_timing`, and `default_theme_timing`. The required CI checks run every merge gate on every platform before the merge

## Measurements

Base, at `ac0aebf7`, release build, on the author's machine: a start with 1,000 posts 55 ms; with a theme of 200 files 61 ms;
two other starts 59 ms and 91 ms; 95 % of answers through the default theme within 3.0 ms, of 10,000 posts within 2.0 ms.
The benchmarks are compared by CI with the same commit.

With US1 finished, a site of 1,000 posts, the default theme alone and then with an empty child, in turns, the shortest of
three rounds of five starts: a start takes 61.2 ms alone and 62.0 ms with the child, 1.3 % longer, where SC-005 allows 10 %;
95 % of answers come within 2.4 ms alone and 2.5 ms with it. As the child has the parent's templates compiled a second
time, compiling those of the default theme takes less than 1 ms of a start. A first measurement seemed to show 12 %: it
compared the child with the starts just after the site was made, which are quicker than all later ones, with or without a
child.

With everything built, measured again in the same way: a start takes 60.2 ms alone and 60.4 ms with the child, 0.5 %
longer; 95 % of answers come within 2.5 ms alone and 2.4 ms with it. The 10,000 random pairs (SC-004) take 0.5 s.

The benchmarks, in instructions against `ac0aebf7`, on Linux on ARM: 34 of 35 were compared, and none costs over 5 % more.
The largest rises are `templates/render` with 2.2 % and `serving/feed` with 1.5 %; `extensions/dispatch` costs 1.7 % less.
`search/words` was not compared: on ARM it does slightly fewer instructions than the 40 million that a comparison needs. CI
compares it on x86, where it does enough.

## The quickstart

Steps 1 to 4 are tests, and passed with all others after the signature. Step 5 is measured above. Step 7 is done: the
project's owner signed the default theme.

Not done: step 6 (SC-001), in which somebody who knows HTML and no programming language changes the footer by the guide alone
in under 10 minutes. It needs a person, and nobody has been named yet. The guide's example itself is a test (step 4).

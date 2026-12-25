# A collection of searches with known best answers

For success criterion SC-006 of `specs/030-site-search/spec.md`: the best answer is the first result of at
least 80 % of the searches, and among the first three of all.

Each language has two files. `<code>.md` has the posts of a small site, each a line `# name | title` and its
text. `<code>.txt` has a search and the name of its best answer in each line. A person who reads all the
titles would choose that answer. The answers were written down before the first run. If the targets are not
reached, the weights change, never this collection.

Three lines end with `| apart`: the published rules of the language do not join the words of the search with
those of the best answer, so the search does not find it. They count as misses in the 80 %. The test fails
if one of them is found, so that this file is corrected when the rules get better.

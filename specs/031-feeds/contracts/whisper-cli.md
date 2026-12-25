# Contract: Commands

No new command, and no other exit code.

- `whisper address resolve /category/sailing/feed/atom/`: the target is the feed. Text: `found  Atom feed of category sailing  <address>`, as for the archive. JSON: `{"type":"feed","format":"atom","of":{…}}`, where `of` is what `address resolve` gives for the archive. The schema `address-resolution` gets `feed`.
- `whisper theme render <FOLDER> feed.xml --context …`: renders a template of a feed as it does those of pages. What a visitor gets at the address of a feed, and whether the theme or WhisperCMS made it, `whisper extension test` shows ([test files](test-file.md)).
- `whisper validate`: the problems of [the configuration](configuration.md).
- `whisper extension validate` and `build`: XML templates, routes for feeds, and `accepts.feeds`.
- `whisper init`: `[feeds]` as a comment in the starter file.

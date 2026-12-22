# Quickstart: Event Bus and Request Phases

1. Build the example of `docs/guide/extensions.md` (host interface 0.3.0), seal it, and install it in a site: `whisper extension install`
   lists its events and says that `observe-requests` is not granted, with the lines to grant it.
2. Start `whisper serve` without the grant: the extension is refused (`capability-not-granted`), with the lines.
3. Commit the grant and start again: the report lists `request.received` for the extension, and the log has its line for
   `system.started`.
4. Ask for a page, a redirect, and a media file: each leaves one line of `request.received`, with method, path, and the headers of
   the list, and no cookie, even when the request had one. The health address leaves none.
5. Stop the server: the line for `system.stopping` appears.
6. Install a second copy under another name whose handler loops: requests are still answered, each within 50 ms more, and the
   second copy goes into quarantine after five failures within a minute.

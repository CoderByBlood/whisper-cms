# Contract: Command Line

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Exit statuses do not change. JSON schemas in `docs/schemas/` are extended.

## `whisper extension validate` and `install`

```text
events
  request.received  each visitor request: method, path, query, some headers   needs observe-requests
  system.started    the server is ready
```

JSON: `events: [{ name, shows, needs }]`. The capabilities section of feature 21 lists `observe-requests` like `log`, with the lines that
would grant it.

## `whisper validate`

New problems of research R2, with their codes.

## `whisper serve`

```text
extensions  acme/stats 1.0.0 (plugin) log observe-requests; events request.received response.sent
```

JSON: each loaded extension gains `events` (registered). An optional `observe-requests` that is not granted is a warning that names
the subscriptions left out.

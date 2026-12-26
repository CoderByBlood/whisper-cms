# Contract: HTTP

| Case | What visitors get |
| ---- | ----------------- |
| A child that overrides nothing | The parent's pages, byte for byte, with the parent's asset addresses, as the files are the same |
| An overridden asset | The same path with another `?v=` |
| An address with the version of a file that was replaced | The present file, not marked as lasting, as today |
| The parent is missing, refused, or does not fit; the child is refused | The built-in pages. Assets of neither theme are served |
| The parent's code is in quarantine | The built-in pages, as for any theme |

No header and no page tells visitors that there is a child. In development, the header `X-Whisper-Template` is joined by `X-Whisper-Template-Theme` with the theme of the template that was used.

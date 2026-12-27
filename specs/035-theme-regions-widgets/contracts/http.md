# Contract: HTTP

| Case | What visitors get |
| ---- | ----------------- |
| A hidden item | What they would get from a site that never had it, byte for byte |
| An item appears at a moment | The widgets have it from the first request at that moment on |
| No widgets, or a theme without regions | The present bytes, but for the new style and block of the default theme |
| A widget with nothing to show | Neither the widget nor its heading; without another, no `aside` |
| Built-in pages, feeds | The present bytes |
| Default theme, every page kind but *landing* | `<aside aria-labelledby="…">` after `main`, named by a heading that only screen readers are told, with a `section` for each widget |

In development, the present header for proposals tells of those for widgets, such as `acme/shop: widget offers applied`.

# Contract: Host Interface 0.3.13 and Templates

Modules for `^0.3` work as before. Components add no call and no event: plugins are not told of uses.

`[components]` in a manifest needs `^0.3.13`, else `incompatible-host`.

## A theme's form of a component

`templates/components/<tag>.html`, such as `components/acme-shop-notice.html`. A theme needs no declaration and no newer host interface for it. A child theme can add or override it.

| Value | Meaning |
| ----- | ------- |
| `values` | The values by name, with defaults: numbers and `true` or `false` as such, dates in RFC 3339, addresses as they lead now. One that is not there is missing |
| `inside` | HTML, shown unchanged; missing for a component without an inside. Components in it already have their own forms |
| `html` | The plain form, with the same inside |

```jinja
<aside class="notice notice-{{ values.kind }}">
{{ inside }}
</aside>
```

- It gets nothing of the page, so a component looks the same wherever the item is shown.
- It is used wherever a theme's template shows an item's `body`. Feeds, also those of a theme, and built-in pages have the plain form.
- If it fails, the component has its plain form, and the warning `a template failed to render` names the template. The limits of a rendering hold for each, and the forms of a page together write at most as much as one rendering may: the rest have the plain form. One that broke a limit is not tried again for the same page.
- A form that leaves out `inside` loses the author's text: the theme's author answers for that, as for all their templates.
- `whisper validate` gives the notice `component-form-not-used` for one whose component no plugin of the site has.

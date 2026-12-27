# Contract: Host Interface 0.3.11 and Templates

Modules for `^0.3` work as before. A theme without locations gets byte for byte what it got.

## Templates

`menus`, for a theme that declares locations, on every page but feeds, and unless the theme's code gives a value of that name:

| Value | Meaning |
| ----- | ------- |
| `menus.<location>.assigned` | Whether the site assigned a menu |
| `menus.<location>.entries` | List of entries |
| `label`, `address`, `current`, `above_current`, `below` of an entry | Text; text or missing; boolean; boolean; list |

No capability is needed. Labels are text and are escaped like every text. Addresses are safe in `href`.

**Recursive loops** are new, in every template:

| Written | Result |
| ------- | ------ |
| `{% for x in xs recursive %}`, also with `if` and `else` | `{{ loop(ys) }}` inside shows the loop again for `ys`. The engine applies the `if` and `else` of the loop only to `xs`, not to `ys` |
| `loop(…)` as part of a larger expression; outside a recursive loop; from another loop inside it | `template-unsafe-place`, or the present code for calls |
| `loop(…)` where the HTML is not in the place where the loop begins, as in an attribute | `template-unsafe-place` |
| A recursion without end | The rendering fails: `wrong-kind` at the depth limit of the engine, or `too-much-work` if the work runs out first |

## The theme's code

The request has `menus` if the theme declares locations: `{"primary":{"assigned":true,"entries":5},"footer":{"assigned":false,"entries":0}}`. `entries` counts those at the top, plugins' included.

Lookup `{"menu":"primary"}`: the list of entries as templates get them; `null` for a location that is not declared. It needs `read-content` and counts as one of the lookups of the call: at most 20, or 100 in one about the sitemap (since feature 38).

## Plugins

```json
{"menu":"primary","at":"start","entry":{"label":"Shop","address":"/shop/","below":[{"label":"Boats","address":"/shop/boats/"}]},"when":{"kinds":["home"],"path":"/shop/"}}
```

Capability `propose-responses`, in handlers of `request.received` and `content.resolved`. `at` is `start` or `end`. `when` is as for insertions, without `format`.

| Case | Refusal |
| ---- | ------- |
| In `response.answering` | `too-late` |
| More than 20 entries of this plugin for the page, or the 17th proposal of a handler | `too-many` |
| An address that a menu may not have | `address` |
| A label or name of a location that breaks a rule; more than 5 levels; neither address nor entries below | `value` |
| Anything else | `malformed` |

| Decision | When |
| -------- | ---- |
| `applied` | The template got it |
| `discarded` | `accepts.menus = false` |
| `not-here` | The condition does not hold; a feed |
| `no-place` | The theme does not declare the location |
| `conflict` | Another answer took the place of the page |
| `no-theme` | A built-in page |

A plugin is told only of refusals, and never what a menu has.

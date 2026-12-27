# Contract: Command Line

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Exit statuses do not change. Each report exists for people and as JSON; the schemas in `docs/schemas/` are extended.

## `whisper extension validate` and `install`

```text
capabilities
  log  required  write lines to the site's log  not granted
To grant them, add this to policy/grants.toml and commit it:
  [grants."acme/gallery"]
  capabilities = ["log"]
```

- Without a site: no word on grants, and that they were not checked.
- If the policy has no file of that kind, the lines include `schema` and `kind`. If the extension has grants, its whole new entry is shown.
- The lines grant everything requested. Optional requests are marked, so that the administrator can leave them out.
- Missing grants do not keep a package from being valid or installed: exit 0.
- JSON: `capabilities: [{ name, need, allows, granted }]` (`granted` is `null` without a site), `grant` (the lines, or `null`).

## `whisper validate`

- A required request that is not granted is a problem, `capability-not-granted`.
- `needless-grant`, `grant-without-extension`, and `optional-not-granted` are notices: shown after the problems, in JSON under `notices`, without effect on the exit status.

## `whisper serve`

```text
extensions  acme/gallery 1.2.0 (plugin) log
```

JSON: each loaded extension gains `capabilities` (granted) and `denied` (optional, not granted). Refused ones are warnings as before, with the new reasons; the one for a missing grant shows the lines that would grant it.

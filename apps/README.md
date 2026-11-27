# Packages

A package is a directory under `/apps/<id>/`:

```
apps/<id>/
  manifest.json
  main.be
  icon.bmp        # optional
```

## manifest.json (v0.1)

| Field | Type | Meaning |
|---|---|---|
| `id` | string | Unique package id (`[a-z0-9._-]`) |
| `name` | string | Display name |
| `version` | string | Semver-ish version |
| `entry` | string | Berry script, usually `main.be` |
| `icon` | string | Optional icon path |
| `permissions` | array | `time`, `fs:app`, `fs:shared`, `net`, `ble`, `gpio`, `power` |
| `min_os` | string | Minimum OS version |

## Lifecycle (planned)

- `on_start()` — build the UI and initial state
- `on_tick(ms)` — optional periodic update
- `on_touch(event)` — optional raw touch event
- Named callbacks passed to `ui.button(label, "callback_name")`

v0.1 of the interpreter supports functions, lists, maps, strings, numbers,
`if`/`elif`/`else`, `while`, `for x : iterable`, `break`, `continue` and
`return`. Classes, exceptions and anonymous functions are planned for v0.2.

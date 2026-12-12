# Python

formvfx ships a small Python package, `formvfx`, that drives the open project through the same commands as the menus, the agents and the command line. It uses only Python's standard library.

## Running scripts

- **From an agent:** the `run_python` MCP tool takes `code` (or a `.py` `path`) and an optional `seconds` limit, and returns `stdout`, `stderr` and the exit code.
- **From your own Python:** add the repository's `python` folder to `sys.path` (or `PYTHONPATH`) and `import formvfx`. It talks to the engine at `FORMVFX_URL`, or at `http://127.0.0.1:$FORMVFX_PORT` (8250 by default).
- **With the desktop app's engine:** `formvfx-engine --python script.py` runs a script with the package already importable, using the Python inside the app.

## The package

| Call | Does |
| --- | --- |
| `run(command, **params)` | Any command by id; returns its result. |
| `state()` | The project summary. `undo()` steps back once. |
| `comp(name_or_id=None)` | A composition; with no argument, the active one. `comps()` lists them. |
| `new_comp(name, width, height, duration, frame_rate)` | Makes a composition. |
| `Comp.add_solid`, `add_text`, `add_shape`, `add_procedural(recipe)` | New layers. |
| `Comp.layers`, `Comp.layer(name_or_id)`, `Comp.info()`, `Comp.variants(*presets)` | Read the composition; add aspect variants. |
| `Layer.prop(path)` | A property: `.value`, `.set(value)`, `.key(time, value)`, `.expression(text)`. |
| `Layer.effect(effect, **params)`, `Layer.recipe(name, **params)`, `Layer.anchor(h, v)` | Effects, recipes and frame anchors. |
| `render_frame(comp, time, path)` | Saves a PNG. |

Errors from formvfx raise `formvfx.FormvfxError` with formvfx's own message.

## Limits

Scripts started by `run_python` run in a separate process with a time limit (60 seconds by default, 600 at most), with output cut at 64 KB, in a clean environment (only the path, home, temporary and language settings are passed on) and with the agent workspace's `scripts` folder as their working folder. Their changes ask for permission the same way as the agent that started them. This keeps a runaway script from stopping formvfx; it is not a security sandbox, because the script runs as you and can read your files and use the network.

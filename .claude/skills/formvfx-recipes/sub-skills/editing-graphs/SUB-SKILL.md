---
name: editing-graphs
description: Change a procedural recipe already on a formvfx layer without rebuilding it. Read the graph, preview any node, add, remove, connect and disconnect nodes, set values, change the output, expose settings, and compare, export or import recipes. Use when a recipe on a layer needs adjusting or the person asks what a recipe is doing.
---

# editing graphs

Each `proc.*` command changes one thing and is one undo step, so edits are small and the person can step back through them. Every command takes `layer` and `recipe` (the recipe group's uid or name; optional when the layer has one recipe) and names nodes by uid or by name.

## Read it first

`proc_graph {layer}` returns the recipe's nodes (uid, name, effect, enabled, whether input 1 is taken, current parameter values), its links `{from, to, input}`, its output node and its exposed settings. Read it before editing; guessing a node's uid is the usual cause of a failed edit.

`proc_preview {layer, node}` shows that node's picture alone, small, at the current time (or `time`), without changing the project. Walk the graph node by node with it when the result is wrong: the first node whose picture surprises you is where the fault is.

## The edits

| Command | Does |
| --- | --- |
| `proc.add {effect, name?, params?, from?, output?}` | Adds a node; `from` links an existing node's output into its input 0; it becomes the output unless `output: false` |
| `proc.remove {node}` | Removes it and joins the links that ran through it |
| `proc.connect {from, to, input?}` | Feeds `from` into `to`'s input 0 or 1, replacing what fed it; refuses a loop |
| `proc.disconnect {to, input?}` | Unlinks an input; an unlinked input 0 takes the layer |
| `proc.set {node?, params?, enabled?, exposed?, output?, description?}` | Node values, on or off, exposed settings by name, which node is the output |
| `proc.expose {node, param, name?, remove?}` | Offers a node parameter as a recipe setting, or takes it away |

All run through `execute` (or `batch` to make several one undo step):

```json
["batch", {"label": "Softer wobble", "steps": [
  {"command": "proc.set", "params": {"layer": "Footage", "node": "Wobble", "params": {"amountX": 12, "amountY": 12}}},
  {"command": "proc.add", "params": {"layer": "Footage", "effect": "Gaussian Blur", "from": "Wobble", "params": {"blurriness": 2}}}
]}]
```

Node parameters are also ordinary effect properties: `prop.set`, `set_keyframes` and expressions work on them through the paths `get_layer` shows.

## Compare, export, import

- `recipe.diff {a, b}` compares two recipes (names or objects): nodes added, removed or changed, and changed links or exposed settings. Use it to tell the person what an edit changed against the library version.
- `recipe.export {path, recipe?, layer?}` writes a `.fvxrecipe` file; `recipe.import {path, name?, overwrite?}` checks one and copies it into the library.
- `recipe_save` keeps the edited recipe in the library under a name (`../library-and-apply/SUB-SKILL.md`).

## The person's view

The Recipe Editor panel (Window > Show Recipe Editor, or `execute window.panel {panel: "recipeEditor"}`) shows the selected layer's graph, a preview and the library; it follows every edit made through these commands, so the person can watch the graph change. Effect Controls shows each node's settings under the recipe.

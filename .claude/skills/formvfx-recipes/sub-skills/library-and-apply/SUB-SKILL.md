---
name: library-and-apply
description: Find a procedural recipe in formvfx's library, read its settings, apply it to one or many layers, make a procedural layer, and save a finished look to the library. Use when a request matches a backdrop, texture, glow, film look, distortion or reveal that a recipe already makes, or when the person wants a look kept or reused.
---

# library and apply

The library is the cheapest path in formvfx: three small calls replace a hand-built stack. Use it first and build only when nothing fits.

## Find

`recipe_list` returns one line per recipe: name, description, tags, source (`built-in` or `library`) and exposed setting names, plus `inProject`, the recipes already on layers. Filter with `search` (matches name and description) or `tag` (the built-ins use `background`, `texture`, `pattern`, `noise`, `gradient`, `look`, `film`, `retro`, `colour`, `glow`, `light`, `stylize`, `distort`, `transition`, `element`, `text`, `shader`). `../../references/built-in-recipes.md` has the built-ins with every setting, so for a built-in you can often skip straight to applying.

Choose by what the description says it looks like and whether it replaces the layer or changes it. A recipe that replaces the layer wants a solid or a procedural layer, not the person's footage.

## Read the settings

`recipe_describe {recipe}` gives each exposed setting's name, type (`scalar`, `color`, `enum`, `vec2`, `point`, `bool`), default, slider range and options. Those names are the keys `recipe_apply` takes.

## Apply

```json
["recipe_apply", {"recipe": "Energy Field", "layer": "BG", "params": {"Scale": 300, "Bright Colour": "#ff5ad1", "Glow": 1.6}}]
```

- `layers` applies the same recipe to several layers in one undo step.
- `first: true` puts it above the layer's other effects; by default it goes last.
- A setting name it does not know fails the call and lists the right names; nothing is applied.
- The result names the recipe group's uid and each node's uid per layer, which `proc_graph` and the `proc.*` commands take.

Then look: `proc_preview {layer}` for the recipe alone, `render_frame` for the composition.

## A procedural layer

`execute layer.newProcedural {name?, recipe?, params?}` adds a layer the size of the composition whose picture is made by a recipe. Without `recipe` it starts with one Transparent node, ready for `proc.add`. With one, it is the fastest way to a generated backdrop:

```json
["execute", {"command": "layer.newProcedural", "params": {"name": "Sky", "recipe": "Cloudy Sky", "params": {"Cloud Size": 520}}}]
```

## Animate a setting

Exposed settings set values once. To move them over time, keyframe the node parameter behind them: `proc_graph {layer}` shows nodes and parameter ids, `get_layer` the property paths, `set_keyframes` the keys. Evolution, Drift, Threshold, Rotation and Speed are the settings usually animated; an expression like `time * 60` on Evolution gives steady motion with no keys.

## Save

When a look is right and the person may want it again, `recipe_save {layer, name, description, tags}`. Without `recipe` it saves the layer's recipe, or, if the layer has none, its whole effect stack in order as a recipe. It writes `~/.formvfx/recipes/[name].fvxrecipe`; `overwrite: true` replaces one of the same name. Write the description as what it looks like and when to use it, because that line is how the next agent chooses it. Expose the few settings someone would change, with plain names (`proc.expose`, see `../editing-graphs/SUB-SKILL.md`), before saving.

`recipe.export {path, recipe}` and `recipe.import {path}` move a recipe file between computers.

## Turn existing effects into a recipe

`execute recipe.fromSelection {layer, effects?}` moves the layer's effects (or the listed ones) in order into one recipe without changing the picture. Use it before saving a look the person built by hand.

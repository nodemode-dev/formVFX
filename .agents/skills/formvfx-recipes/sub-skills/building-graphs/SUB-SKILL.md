---
name: building-graphs
description: Design a new procedural recipe graph in formvfx and send it whole with recipe_build, covering choosing nodes, chaining them, feeding second inputs for blends, mattes and displacement, exposing settings, and fixing every validation problem in one round. Use when no library recipe fits a look or generated picture.
---

# building graphs

Send the whole graph in one `recipe_build` call. It is checked completely before anything changes; when something is wrong, nothing is applied and every problem comes back in one answer, so a build takes one or two calls, never a dozen. `../../references/recipe-format.md` is the field-by-field reference; this file is how to think the graph through.

## Think in pictures, then in nodes

1. Name the pictures the look needs: the layer itself, anything drawn from nothing (noise, a gradient, cells, a shader), and the steps that combine them.
2. Each drawn picture starts from a Solid Colour node (`fx.recipe.solid`) followed by a Procedural effect, so it ignores the layer. Not Transparent: most Procedural effects draw only where their input is opaque, so after Transparent they draw nothing. A picture from another layer comes in through a Layer Input node (`fx.recipe.layer` with the layer's id), with no precomposition.
3. Combine with the two-input nodes: Blend Inputs for over, add, screen and the rest; Matte From Input to cut one picture by another; Displace By Input to push one picture by another's brightness.
4. Finish with ordinary one-input effects (colour, blur, glow) chained after.
5. Expose the two to five settings someone would change, named in plain words.

## Straight chains

A plain stack of effects is a list of nodes with no `links` field: they are chained in order.

```json
["recipe_build", {"layer": "Title", "recipe": {
  "name": "Warm Bloom",
  "description": "A warm, soft bloom on bright parts of the layer.",
  "nodes": [
    {"key": "glow", "effect": "Glow", "params": {"Glow Radius": 45}},
    {"key": "tint", "effect": "Tint", "params": {"Map White To": "#ffd2a0"}}
  ],
  "exposed": [{"node": "glow", "param": "Glow Radius", "name": "Size"}]
}}]
```

## Graphs with a second input

When any node needs a second picture, write every link yourself; an explicit `links` list replaces the automatic chain.

```json
["recipe_build", {"layer": "Footage", "recipe": {
  "name": "Liquid Wobble",
  "description": "The layer pushed around by slow, soft noise.",
  "nodes": [
    {"key": "blank", "effect": "fx.recipe.solid"},
    {"key": "noise", "effect": "Fractal Noise", "name": "Wobble Noise", "params": {"Scale": 380}},
    {"key": "push", "effect": "fx.recipe.displace", "name": "Wobble", "params": {"amountX": 25, "amountY": 25}}
  ],
  "links": [
    {"from": "blank", "to": "noise"},
    {"from": "noise", "to": "push", "input": 1}
  ],
  "output": "push",
  "exposed": [{"node": "push", "param": "amountX", "name": "Strength"}, {"node": "noise", "param": "Evolution", "name": "Evolution"}]
}}]
```

`push` has no link into input 0, so it moves the layer; its input 1 is the noise.

Keys exist only inside the recipe JSON. On the layer, a node is known by its uid (the result of `recipe_build` maps each key to its uid) and by its `name`, which defaults to the effect's name. Give a node a `name` when you will edit or keyframe it later, so later calls can say `"node": "Wobble"`.

## When validation answers

The answer is a list of lines such as ``node `noise`: Fractal Noise has no parameter `Size` (it has ...)``. Each line names the node key and lists the valid choices. Fix every line, send the whole recipe again. `recipe_validate {recipe}` runs the same check without applying, for a recipe you are still assembling or one the person pasted.

Parameter ids and names both work; ids never change between versions, so prefer them in recipes you save. `list_effects {query, detail: true}` or `execute proc.nodeKinds {search}` lists an effect's parameters.

## After building

1. `proc_preview {layer}` for the result; `proc_preview {layer, node: "noise"}` for any step in the middle. A wrong result is usually a missing or misrouted link, which the preview of each node shows at once.
2. `render_frame` in the composition.
3. Adjust with `proc.set` (values), `proc.connect` (routing) or the exposed settings, rather than building again; see `../editing-graphs/SUB-SKILL.md`.
4. Offer to `recipe_save` it when it works.

# Recipe format

The same JSON shape is what `recipe_build` takes as `recipe`, what `recipe_validate` checks, what `recipe_save` and `recipe.export` write as a `.fvxrecipe` file, and what the library reads from `~/.formvfx/recipes`.

## Fields

| Field | Required | Meaning |
| --- | --- | --- |
| `name` | yes for saving | Shown in the library and in Effect Controls. |
| `description` | no | One sentence: what it makes and when to use it. Agents choose recipes by it, so say what it looks like. |
| `tags` | no | Words for `recipe_list`'s `tag` filter. Reuse the built-ins' words where they fit: `background`, `texture`, `pattern`, `noise`, `gradient`, `look`, `film`, `retro`, `colour`, `glow`, `light`, `stylize`, `distort`, `transition`, `element`, `text`, `shader`. |
| `nodes` | yes | Steps in order: `{key, effect, name?, params?, enabled?}`. `key` is your own short name, unique in the recipe. `effect` is an effect id (`fx.blur.gaussian`) or display name (`Gaussian Blur`), or a recipe node (below). `params` maps parameter ids or names to values. |
| `links` | no | `{from: key, to: key, input?: 0 to 3}`: the picture out of `from` goes into `to`'s input. Input 0 is the picture a node changes; input 1 exists only on nodes that take a second picture; inputs 2 and 3 only on GLSL Shader (`iChannel2`, `iChannel3`). Leave the field out entirely and the nodes are chained in order, like stacked effects; give `[]` for no links at all. |
| `output` | no | The key whose picture the recipe gives back. Default: the last node. |
| `exposed` | no | `{node: key, param, name?}`: a node parameter offered as a recipe setting under `name`, which `recipe_apply`'s `params` and `recipe_describe` use. |
| `values` | no | Value nodes `{key, op, ...}`: numbers, vectors, colours and paths worked out each frame. `op` and its fields are listed by `proc.valueKinds` and in `sub-skills/node-catalogue/SUB-SKILL.md`. An input field names another value node's key or holds a literal. |
| `binds` | no | `{node: key, param, value: value key, component?}`: the node parameter follows that value node every frame. The socket types must fit: a number drives a number (or every component of a point or colour, or one `component`), a vector a point, a colour a colour. A mismatch is a validation problem and nothing is applied. Saving a layer's recipe keeps its binds. |
| `anchor` | no | `{horizontal, vertical, margin?, scaleWith?}` as in `layer.anchorToFrame`: applying the recipe anchors the layer to the frame too, so a responsive lower-third is one call. Saving from an anchored layer keeps it. A recipe may be only an anchor, with `nodes: []`. |

## How a graph is read

- An input 0 with no link takes the picture the recipe received (the layer as it arrives, after any effects above the recipe).
- Only the output node and what feeds it are used. A node nothing links from, and that is not the output, does nothing.
- A recipe without a `links` field is chained in node order, so a straight list of effects needs no links. As soon as you give `links`, give all of them: an explicit list replaces the automatic chain.
- A node is evaluated once per frame however many nodes read it, so one noise node can feed both a displacement and a matte.
- Loops are refused.

## Recipe nodes

| Effect id | Name | Inputs | Parameters |
| --- | --- | --- | --- |
| `fx.recipe.solid` | Solid Colour | none used | `color` (default black), `opacity`: an opaque start for a drawn picture |
| `fx.recipe.clear` | Transparent | none used | none: a clear start, for drawings that leave the rest transparent |
| `fx.recipe.layer` | Layer Input | none used | `layer` (a layer id from `get_comp`), `source` (Effects and Masks, or Source), `fit` (Center or Stretch to Fit) |
| `fx.recipe.blend` | Blend Inputs | 0 under, 1 over | `mode` (Normal, Add, Multiply, Screen, Overlay, Difference, Subtract, Lighten, Darken, Behind), `opacity` (percent), `swap` |
| `fx.recipe.matte` | Matte From Input | 0 kept, 1 matte | `channel` (Alpha or Luminance), `invert` |
| `fx.recipe.displace` | Displace By Input | 0 moved, 1 map | `amountX`, `amountY` (pixels at full brightness), `wrap` |
| `fx.recipe.transform` | Transform Image | 0 | `offset` [x, y], `scale` (percent), `rotation` (degrees), `tile` |
| `fx.recipe.shader` | GLSL Shader | 0 and 1 as `iChannel0`, `iChannel1` | `code`, `p1` to `p4`, `color` |

Every other effect is a one-input node with its own parameters (`list_effects` with `detail`, or `proc.nodeKinds`). The Procedural category holds the effects that draw a picture (gradients, fractal noise, cells, checkerboards, lightning); put a Solid Colour node before them when the recipe should ignore the layer. Most of them, and Fractal Noise, draw only where the picture they receive is opaque, so after a Transparent node they draw nothing; use Transparent only for drawings such as lightning that make their own alpha.

## What validation reports

`recipe_validate` and a failed `recipe_build` list every problem at once, each naming the node key: an effect that does not exist, a parameter the effect does not have, a value of the wrong type (a colour where a number belongs), a link to or from a key that is not a node, input 1 on a node that takes one picture, an exposed parameter that does not exist, a repeated key, a loop, and GLSL compile errors with the line in the shader's own code. Fix them all and send the recipe again.

## Example: noise that dissolves the layer in

```json
{
  "name": "Smoky Dissolve",
  "description": "The layer appears through soft, drifting smoke; keyframe Reveal from -100 to 100.",
  "tags": ["reveal"],
  "nodes": [
    {"key": "noise_base", "effect": "fx.recipe.solid"},
    {"key": "noise", "effect": "Fractal Noise", "params": {"Scale": 260, "Contrast": 160}},
    {"key": "cut", "effect": "fx.recipe.matte", "params": {"channel": "Luminance"}}
  ],
  "links": [
    {"from": "noise_base", "to": "noise"},
    {"from": "noise", "to": "cut", "input": 1}
  ],
  "output": "cut",
  "exposed": [{"node": "noise", "param": "Brightness", "name": "Reveal"}]
}
```

`cut`'s input 0 has no link, so it is the layer; input 1 is the noise. Check parameter names against `list_effects` before relying on an example; `recipe_validate` will say if one is wrong.

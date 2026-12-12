# Procedural recipes

A recipe is a small graph of effects that lives on a layer like one effect. Each step in it is a node; links carry one node's picture into another node's input. A recipe can make a picture from nothing (a procedural layer), restyle the layer it sits on, or mix the two. Recipes are saved with the project, undo in one step, and can be kept in a library and applied again by name, by you or by an agent.

## Where to find them

| Place | What it does |
| --- | --- |
| Layer > New > Procedural Layer | A new layer whose picture is made by a recipe. It starts with one Transparent node. |
| Effect > Effects to Recipe | Moves the selected layer's effects, in order, into one recipe. The picture does not change. |
| Window > Show Recipe Editor | The node view of the selected layer's recipes, a live preview and the recipe library. |
| Effect Controls | Every node's settings show under the recipe like ordinary effects; a recipe's menu has Edit Recipe Graph. |
| Effects & Presets, Procedural | The single effects that draw pictures (gradients, noise, cells, checkerboards, lightning and more). They work as nodes too. |

## The Recipe Editor

- The bar picks which of the layer's recipes to edit, adds a node after the selected one, sets the selected node as the output, removes it, and holds Effects to Recipe, Save to Library and New Procedural Layer.
- Click a node to select it; the preview shows the picture at that node.
- To connect, click the round port on the right of one node, then a port on the left of another. Nodes that take a second picture (Blend Inputs, Matte From Input, Displace By Input) show a second port. Esc cancels; Shift-click a left port to disconnect it.
- A left port with no link takes the picture the recipe received, so a plain chain of nodes behaves exactly like the same effects stacked.
- The output node (marked with a line under it) is what the recipe gives back; without one it is the last node.
- The library on the right lists the built-in recipes and your own; type to filter, Apply puts one on the selected layer.

## Recipe nodes

Any effect is a node. These exist only for recipes:

| Node | What it does |
| --- | --- |
| Solid Colour | An opaque colour (black by default), to start a picture drawn from nothing. Most Procedural effects draw only where the picture they receive is opaque, so start noise, gradients and cells from this node. |
| Transparent | A transparent picture, for drawings that should leave the rest clear, such as a lightning bolt over footage. |
| Layer Input | Another layer of the composition (with its effects and masks, or its source alone), so a recipe can use a second layer as a map or a picture without a precomposition. |
| Blend Inputs | Puts input 1 over input 0 with a blend mode (Normal, Add, Multiply, Screen, Overlay, Difference, Subtract, Lighten, Darken, Behind), an opacity and Swap Inputs. |
| Matte From Input | Keeps input 0 where input 1 is opaque (Alpha) or bright (Luminance), with Invert. |
| Displace By Input | Pushes input 0's pixels by input 1's brightness, horizontally and vertically, optionally wrapping around. |
| Transform Image | Moves, scales and turns the picture inside the recipe, optionally tiling it. |

## The GLSL Shader node

The GLSL Shader node runs a fragment shader on the graphics card. Write a `mainImage(out vec4 fragColor, in vec2 fragCoord)` function; these are ready to use:

| Name | Meaning |
| --- | --- |
| `iResolution` | The picture size in pixels. |
| `iTime`, `iTimeDelta`, `iFrame`, `iFrameRate` | The layer time in seconds, one frame's length, the frame number and the frame rate. |
| `iChannel0`, `iChannel1` | Input 0 and input 1, sampled with `texture(iChannel0, uv)`. |
| `params` | A `vec4` of Parameter 1 to 4 from the node's settings (`params.x` to `params.w`); keyframe them or expose them. |
| `color` | A `vec4` of the node's Colour setting. |
| `iMouse`, `iDate` | Zero and the current date, for shaders that read them. |

The y axis goes up, as most shader examples expect. A mistake in the code is reported with its line number in the Recipe Editor and in `proc.preview`; until it is fixed the node passes its input through. Without a graphics card the node also passes its input through.

## Built-in recipes

Soft Gradient Background, Energy Field, Cloudy Sky, Cell Texture, Checker Backdrop, Lightning Strike, Film Look, Retro Scanlines, Neon Glow, Duotone, Glowing Edges, Poster Pop, Heat Haze, Wavy Distortion, Kaleidoscope, Noise Displace, Noise Reveal, Glow Over Original, Vignette, Shader Plasma and Mosaic Tiles. `recipe.list` gives each one's description and the settings it exposes.

## Your own recipes

Save to Library (or `recipe.save`) writes `~/.formvfx/recipes/<name>.fvxrecipe`. A `.fvxrecipe` is JSON:

```json
{
  "name": "Warm Glow",
  "description": "A warm glow over the layer.",
  "tags": ["glow"],
  "nodes": [
    {"key": "glow", "effect": "Glow", "params": {"Glow Radius": 40}},
    {"key": "tint", "effect": "Tint", "params": {"Map White To": [1, 0.8, 0.5, 1]}}
  ],
  "links": [{"from": "glow", "to": "tint"}],
  "output": "tint",
  "exposed": [{"node": "glow", "param": "Glow Radius", "name": "Size"}]
}
```

`recipe.validate` lists every problem in a recipe at once. `recipe.export` and `recipe.import` move recipes between computers; `recipe.diff` compares two.

## Commands

| Command | What it does |
| --- | --- |
| `recipe.list` | Library and project recipes, one line each. |
| `recipe.describe` | A recipe's exposed settings with their types, defaults and ranges. |
| `recipe.apply` | Puts a recipe on layers, with exposed values. |
| `recipe.build` | Makes a recipe from a node list and puts it on a layer. |
| `recipe.validate`, `recipe.diff` | Check and compare. |
| `recipe.save`, `recipe.export`, `recipe.import` | The library. |
| `recipe.fromSelection` | Effects to Recipe. |
| `layer.newProcedural` | Procedural Layer. |
| `proc.nodeKinds`, `proc.graph`, `proc.preview` | Look at nodes and graphs. |
| `proc.add`, `proc.remove`, `proc.connect`, `proc.disconnect`, `proc.set`, `proc.expose` | Edit a graph; each is one undo step. |

Agents have the same lanes as MCP tools (`recipe_list`, `recipe_describe`, `recipe_apply`, `recipe_build`, `recipe_validate`, `recipe_save`, `proc_graph`, `proc_preview`) and a `recipes` guide topic; the `formvfx-recipes` skill teaches them when to reach for a recipe.

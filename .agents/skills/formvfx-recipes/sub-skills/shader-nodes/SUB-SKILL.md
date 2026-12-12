---
name: shader-nodes
description: Write, port and debug GLSL Shader nodes in formvfx recipes, covering the mainImage entry point, the built-in uniforms, reading the layer and a second input, driving shader parameters from keyframes, and reading compile errors by line. Use when a look needs custom pixels no effect makes, or the person pastes fragment shader code.
---

# shader nodes

The GLSL Shader node (`fx.recipe.shader`) runs a fragment shader on the graphics card for every frame. Use it for patterns, procedural art and pixel tricks that no effect makes. For anything an effect already does, use the effect: it renders without a graphics card and its settings are easier for the person to read.

## What the code looks like

Write one function; formvfx adds the declarations and the real `main` around it.

```glsl
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
  vec2 uv = fragCoord / iResolution.xy;
  vec4 src = texture(iChannel0, uv);
  float wave = 0.5 + 0.5 * sin(uv.x * 40.0 * params.x + iTime * 3.0);
  fragColor = vec4(mix(src.rgb, color.rgb, wave * params.y), src.a);
}
```

| Name | Meaning |
| --- | --- |
| `fragCoord` | The pixel, with y going up from the bottom, as most shader examples expect |
| `iResolution` | The picture size in pixels (`.xy`) |
| `iTime`, `iTimeDelta`, `iFrame`, `iFrameRate` | Layer time in seconds, one frame's length, frame number, frame rate |
| `iChannel0` | Input 0 (the layer when unlinked); sample with `texture(iChannel0, uv)` |
| `iChannel1` | Input 1, when a node is linked into it |
| `iChannel2`, `iChannel3` | Inputs 2 and 3, linked with `input: 2` and `input: 3`; transparent when nothing is linked |
| `params` | `vec4` of Parameter 1 to 4 (`params.x` to `params.w`), each 0 to 1 on its slider unless an `@param` line names it |
| `// @param name default min max` | Up to four such comment lines name Parameter 1 to 4 in order: the name becomes a constant in the code and the node's setting name, `default` its starting value, `min` and `max` its slider range |
| `color` | `vec4` of the node's Colour setting |
| `iMouse`, `iDate` | Zero, and the current date |

The language is GLSL 4.50. Write plain functions and `float` literals with a decimal point (`3.0`, not `3`), because integer and float do not mix implicitly.

## Putting it in a recipe

A shader that draws from nothing ignores `iChannel0`; one that changes the layer reads it. Set the code as the node's `code` parameter, and expose `p1` to `p4` and `color` under plain names so the person can tune it:

```json
["recipe_build", {"layer": "BG", "recipe": {
  "name": "Ripple Tint",
  "description": "Moving ripples that tint the layer toward a colour.",
  "nodes": [{"key": "fx", "effect": "fx.recipe.shader", "params": {"code": "void mainImage(out vec4 fragColor, in vec2 fragCoord) { ... }", "p1": 0.4, "p2": 0.6, "color": "#3ad1ff"}}],
  "exposed": [{"node": "fx", "param": "p1", "name": "Frequency"}, {"node": "fx", "param": "p2", "name": "Amount"}, {"node": "fx", "param": "color", "name": "Tint"}]
}}]
```

In JSON the code is one string: newlines as `\n`, quotes escaped. Keyframing `p1` to `p4` animates the shader through ordinary keyframes; `iTime` animates it by itself.

Named parameters read better than `params.x`. With `// @param rings 8 1 30` as the first line, the code uses `rings` directly, the node shows a Rings setting from 1 to 30 starting at 8, and `params: {"rings": 12}` in the recipe sets it by that name.

## Compile errors

`recipe_validate` and `recipe_build` compile the code first and report errors with the line number in your code, for example `line 3: Unknown variable: uvv`. After the recipe is on a layer, `proc_preview` returns `shaderError`. While the code does not compile, or when the computer has no usable graphics card, the node passes its input through unchanged, so a broken shader shows as no change rather than as black. Read the error, fix the line, set the code again with `execute proc.set {layer, recipe, node, params: {code}}`, and preview.

## Porting a pasted shader

Most single-pass shaders written for the common online playground format port by pasting: the same `mainImage` signature and `iResolution`, `iTime`, `iChannel0` names. Check three things: the inputs it samples (`iChannel0` to `iChannel3`, linked into inputs 0 to 3), any extra uniforms it expects (map them to `params` or `color`), and multi-pass buffers (not supported: chain separate shader nodes instead, each reading the previous one through input 0). Respect the shader's licence; tell the person when the source does not allow reuse.

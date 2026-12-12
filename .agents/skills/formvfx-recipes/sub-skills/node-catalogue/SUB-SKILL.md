---
name: node-catalogue
description: The typed sockets of formvfx recipes and the value nodes that carry numbers, vectors, colours and paths, with the audio and table sources and the operators that drive masks, shape groups, text animators and any other property. Use when a setting should move by itself, follow audio or data, or when a bind or proc_bind call fails on a socket type.
---

# Node catalogue: sockets, value nodes and operators

Load this when a graph needs numbers, colours, points or paths that change over time, when a recipe should react to audio or a data file, or when the person wants a mask, a shape, a text animator or any other property driven procedurally without keyframes.

## Sockets

Every link and binding carries one type. Getting the type right is the whole contract: `recipe_build`, `recipe_validate` and `proc_bind` refuse a mismatch and change nothing, naming the node, the parameter and both types.

| Socket | Carried by | Feeds |
| --- | --- | --- |
| image | links between image nodes (any effect, the Recipe Nodes, GLSL Shader) | inputs 0 to 3 of image nodes |
| number | value nodes | number, angle, percent and option settings; every component of a point or colour, or one `component` |
| vector | `vector`, `pathPoint` | point settings (position, centre, offset) |
| colour | `colour`, `mixColour`, `tableColour` | colour settings |
| path | `path`, `selfPath`, `offsetPath`, `tablePath` | mask paths and shape paths |

`execute proc.valueKinds` returns the list below with each node's input sockets; `proc.nodeKinds` returns the image nodes and the value nodes together.

## Value nodes

A value node is `{key, op, ...}`. A field that is an input takes either a literal or the key of another value node, so nodes chain without links.

| op | Gives | Fields |
| --- | --- | --- |
| `const` | number | `value` |
| `vector` | vector | `x`, `y` (numbers or keys) |
| `colour` | colour | `value`: `#rrggbb` or `[r, g, b, a]` |
| `time`, `timecode` | number | `scale`, `offset`; `timecode` takes `unit: seconds or frames` |
| `math` | number | `fn`: add, sub, mul, div, mod, min, max, pow; `a`, `b` |
| `sine` | number | `in` (default time), `frequency`, `amplitude`, `phase` (degrees), `offset` |
| `remap` | number | `in`, `from: [a, b]`, `to: [c, d]`, `ease` (clamped) |
| `clamp`, `quantise` | number | `in` with `min`, `max`, or `step` |
| `smooth` | number | `width` seconds, `samples`: the property's own animation smoothed |
| `wiggle` | number | `frequency`, `amplitude`, `octaves`, `seed`, `base` (default the property's own value) |
| `random` | number | `min`, `max`, `seed`, `hold` (true keeps one value) |
| `self` | number | the property's own value before the graph |
| `audio` | number | `band: n` or `channel: both, left or right` |
| `table` | number | `item`, `column`, `start`, `rate` (rows per second), `smooth` |
| `tableColour` | colour | `item`, `column` of `#rrggbb` cells, `start`, `rate`, `smooth` |
| `tablePath` | path | `item`, `x`, `y` columns, `scale`, `offset`, `closed`: a line chart |
| `mixColour` | colour | `a`, `b`, `t` (0 to 1) |
| `path` | path | `points: [[x, y] or vector keys]`, `closed` |
| `selfPath` | path | the property's own path |
| `offsetPath` | path | `in` (default the own path), `by` (vector) |
| `pathPoint` | vector | `in`, `index` |

## Sources that need a step first

- **Audio.** `execute keys.audioToKeyframes {bands: 8}` makes an Audio Amplitude layer with Left, Right and Both Channels sliders and Band 1 to 8 (log spaced between `minFrequency` and `maxFrequency`, 40 Hz to 12 kHz by default). An `audio` node reads them; without that layer the graph shows an expression error on the property. The Audio Spectrum effect is the picture form of the same idea and works as an image node.
- **Tables.** `execute data.import {path}` reads a CSV, TSV or JSON file as a data item; `data.list` shows its columns. `table`, `tableColour` and `tablePath` read it by item name and column. The rows are copied into the property when it is bound, so a saved recipe keeps working in a project without the file.

## Operators on any property

`proc_bind {layer, prop, operator, params}` puts a one-node graph on a property; `values` and `output` put a whole graph there. The property can be a mask path or feather (`masks/#1/path`), a shape group property (`contents/#1/transform/rotation`), a text animator property (`text/animators/#1/properties/tracking`), an effect parameter or the transform. With no `prop`, every selected property is bound. `proc.binding` reads a property's graph back and `proc.unbind` removes it; a hand-written expression is never touched by `proc.unbind`.

| operator | Does | Typical params |
| --- | --- | --- |
| `wiggle` | smooth random motion around the value | `frequency`, `amplitude`, `seed` |
| `sine` | adds a sine wave to the value | `frequency`, `amplitude` |
| `random` | a random value each frame | `min`, `max`, `seed`, `hold` |
| `quantise` | rounds the value to steps | `step` |
| `smooth` | smooths the property's keyframes | `width` |
| `audio` | follows the audio | `band` or `channel` |
| `table` | follows a data column | `item`, `column`, `rate` |
| `remap` | maps the value from one range to another | `from`, `to` |
| `offsetPath` | moves a path | `by: [x, y]` |

The binding is stored as an expression whose first line records the graph, so it survives save and reload, copies with the layer and is captured by `recipe_save` when it sits on a recipe node.

## Which to use

- A setting should move on its own: a value node bound to it, not keyframes.
- A look should react to music: `keys.audioToKeyframes {bands}` once, then `audio` nodes in binds.
- A chart or a colour sequence from a spreadsheet: `data.import`, then `tablePath` on a shape path or `tableColour` on a fill.
- The same motion on a mask, a shape and a text property: one operator kind, three `proc_bind` calls, or select all three and call it once.

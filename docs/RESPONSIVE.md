# One composition, many sizes

formvfx can make the same composition in several frame sizes (16:9, 9:16, 1:1, 4:5, 4:3 or any size you name) without copying it. Layers that should stay at an edge are anchored to it; everything else scales with the frame or stays relative.

## Anchor layers to the frame

Layer > Transform > Anchor to Frame (`layer.anchorToFrame`):

| Setting | Values | Meaning |
| --- | --- | --- |
| Horizontal | left, center, right, relative, none | Keep the layer's distance to that edge, or its place as a share of the width. None removes the anchor. |
| Vertical | top, center, bottom, relative, none | The same for the height. |
| Margin | pixels, or [x, y] | The least distance kept from an anchored edge. |
| Scale With | none, width, height, fit, fill | Grow or shrink the layer with the frame: by its width, its height, the smaller change (fit) or the larger (fill). |

At the size the composition has when you anchor, nothing moves. When the size changes, in Composition Settings or in a variant, anchored layers follow their edges. Composition Settings no longer shifts anchored layers by the resize anchor. A layer with a parent cannot be anchored; anchor the parent.

## Rules for groups of layers

Composition > Responsive Rules (`comp.responsive`) anchors many layers at once. Each rule has the same settings as Anchor to Frame and matches layers by id (`layers`), by the start of their name (`nameStartsWith`, for example `LT ` for every lower-third layer) or by label colour (`label`). A layer's own anchor wins over a rule. `enabled: false` turns every rule off without deleting them; with no parameters the command lists the rules and the layers each one matches.

## Anchors in recipes

A recipe saved from a layer that has an anchor keeps it (`anchor` in the `.fvxrecipe`), and applying the recipe anchors the layer it is applied to, so a responsive lower-third is one `recipe.apply`. A recipe can be only an anchor, with no nodes.

## Layout

Window > Layout (`layer.layout`) lines layers up and spaces them:

- **Align** to the composition (with a margin), to the selection, or to a key layer (the first selected, or `key`), on any edge or centre.
- **Space** horizontally or vertically: evenly across the target, or with a fixed `spacing` in pixels between layers.

Only positions change (a key at the current time when position is animated), in one undo step.

## Aspect variants

Composition > Aspect Variants (`comp.aspectVariants`) keeps a list of other sizes for the composition:

- `presets: ["9:16", "1:1", "4:5", "4:3"]` adds the standard sizes (1080 wide or high).
- `add: {name, width, height, overrides}` adds your own. An override changes one layer in that variant only: `visible`, `position` [x, y] (which also lifts its anchor), `scale` (percent of its own) or `textSize`.
- `remove: name` takes one away. With no parameters it lists them.

Composition > Render Variants (`comp.renderVariants {output: folder, format}`) adds one Render Queue item per variant, each named after the composition and the variant. Render them together with the Render Queue. `renderQueue.add` also takes `variant`.

## Live Link

`/api/link/info` lists `variants` when the composition has any, and `/api/link/info?variant=9:16` gives that variant's size. `/api/link/frame.png?...&variant=9:16` renders the frame at the variant's size. Requests without `variant` are answered as before. FormEncoder 0.16.0 and later can queue one row per variant.

## Motion vectors and Vector Blur

Effect > Blur & Sharpen > Vector Blur measures the optical flow from each frame of the layer to the next and blurs along it (Shutter and Samples). Set Output to Motion Vectors (pixels) to see the vectors themselves, red for x and green for y in pixels per frame (render to EXR to keep the values), or to Motion Vectors (colour) for a viewable map. Animation > Extract Motion Vectors (`track.extractMotionVectors`) applies it in that mode. Motion the layer gets from its own transform is not in its pixels, so it is not measured; precompose first when that motion should count.

## Planar tracking

Animation > Track Planar Surface (`track.planar`) tracks a four-point mask (or its bounds) forward, backward or both and applies it in one undo step:

| Mode | Does |
| --- | --- |
| `cornerPin` (default) | Pins the target layer's four corners to the surface. |
| `transform` | Moves, turns and scales the target layer with the surface, keeping its own shape. |
| `stabilize` | Holds the tracked layer still: its anchor point, rotation and scale counter the surface's motion. |

`track.planarAnalyze` only tracks, into a Perspective tracker; `track.planarApply` applies that tracker later in any mode. Every frame gets a confidence, the share of the surface's details that still fit (with the inlier count). The answer lists `held` (frames where the surface was lost and the last fit was kept) and `suggestKeyframes` (frames below `confidenceThreshold`, 40 % by default). `track.status` shows the same confidence over time and `lowConfidence`.

Live Link's `audio` takes `variant` too; variants change the picture, not the sound, so the audio is the same.

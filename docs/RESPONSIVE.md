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

Animation > Track Planar Surface (`track.planar`) tracks a four-point mask (or its bounds) forward, backward or both and can corner-pin a target layer to it in one undo step. Its answer lists `held`: the times where the surface was lost and the last good fit was kept, which are the frames to set by hand.

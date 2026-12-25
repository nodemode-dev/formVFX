# Manual: Compositions and Layers

Compositions hold layers on a timeline; layers hold properties, masks and effects. Part of the [[User-Manual]].

## Compositions

- Composition > New Composition sets size, frame rate, duration and background colour. Composition Settings changes them later, including the 3D Renderer (Classic or Advanced).
- Duplicate Composition, Trim Comp to Work Area and the crop commands work on the active composition.
- Responsive Design keeps one composition in several frame sizes (16:9, 9:16, 1:1, 4:5, 4:3 or your own) with layers anchored to edges and protected regions in precomps; see `docs/RESPONSIVE.md`.
- The composition's edge always shows as a thin outline in the viewer, so a black composition stays visible.

## Layers

Layer > New adds **Text**, **Solid**, **Light**, **Camera**, **Null Object**, **Shape Layer**, **Adjustment Layer**, **Selection-Aware-Fill Layer**, **3D Primitive** (cube, sphere, plane, torus, cone, cylinder) and **Procedural Layer** (a recipe, see [[Manual-Effects-and-3D]]).

- **Switches**: video, audio, solo, lock, shy, collapse, quality, effects, frame blending, motion blur, adjustment and 3D.
- **Lock** keeps a layer from being moved, changed, reordered or deleted until it is unlocked, and Select All leaves it out. Its video, audio, solo and shy switches, name, comment and label still work, and so do the values in Template Controls. Edits to the whole composition, such as Composition Settings or Trim Comp to Work Area, include locked layers.
- **Blend mode** (39 modes), **parent** and **track matte** per layer.
- **Track Matte** (the Timeline column, or the Layer menu) cuts a layer with any other layer: choose the matte layer, then Alpha, Alpha Inverted, Luma or Luma Inverted. The matte layer is hidden while it is used and comes back when the matte is removed or changed. Greyed layers have no picture to cut with. The matte works between its layer's in and out points.
- **Layer > Pre-compose** moves layers into a precomp. A matte layer pre-composed on its own stays the matte of the layers that used it.
- **Layer > Time**: time stretch, time remapping, freeze frames, time reversal and Reset Time Offset.
- **Layer > Frame Blending**, including Pixel Motion.
- **Layer > Layer Styles**: the nine styles with Blending Options and Global Light.
- **Edit > Split Layer**, **Lift Work Area** and **Extract Work Area** cut layers by time.
- **Layer > Markers** and the Markers panel add markers with chapters, URLs, cue points and protected regions.
- **Layer > Cloner > Create Cloner** repeats a layer with live per-copy offsets.

## Snapping

With **Snapping** on (the checkbox at the right of the toolbar), moving a layer or dragging its scale handles snaps edges and centre to the composition, to other layers and to guides, with a line in the accent colour. Hold Ctrl (Cmd on macOS) while dragging to flip snapping for that drag. Scale handles snap when the layer is 2D and rotated by 0, 90, 180 or 270 degrees.

## The Flowchart

Composition > Composition Flowchart shows the composition as a graph you can edit.

- Turn on **Layers**: drag a layer's link port onto another layer to parent it; drag its matte port to use a layer as the track matte. Click a link to change or remove it.
- Turn on **Effects**: each effect is a node; drag one onto another effect of the same layer to reorder. Right-click a layer for Add Effect, an effect for Effect Enabled, Move Earlier, Move Later, Duplicate Effect and Remove Effect.
- An effect with a layer parameter (Displacement Map, Set Matte and others) has a link port you drag onto a layer.
- Double-click a recipe to open it in the Recipe Editor.

## Related

[[Manual-Animation]] · [[Manual-Text-Shapes-and-Masks]] · [[Manual-Projects-and-Footage]]

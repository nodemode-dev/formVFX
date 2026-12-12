# 3D models, mesh recipes and render passes

## Model formats

Layer > New > 3D Model Layer, or File > Import, reads glTF and GLB, OBJ, STL, PLY, 3MF and FBX. FBX is read through FormShot's `fsh-io` and the ufbx library: meshes with their node transforms, base colour, opacity, metalness, roughness and emission, and base colour textures that sit next to the file or are embedded in it. A Z-up file is turned to Y-up. Skins, blend shapes and animation in an FBX are not read.

## Mesh recipes

A mesh recipe is a chain of mesh nodes on a 3D model or primitive layer. The nodes run in order on the layer's own mesh, in layer space, before the layer's transform, and the result is cached until a node or the source changes.

| Node | What it does |
| --- | --- |
| Subdivide | Catmull-Clark (smooths and rounds) or bilinear (only splits faces), 1 to 4 levels. |
| Transform | Moves, turns and scales the mesh inside the layer. |
| Instance | Copies the mesh onto a list of points or a grid, at a scale. |
| Primitive | A cube, sphere, plane, torus, cone or cylinder, in place of the mesh or added to it. |
| Model | Another model item's mesh, in place of the mesh or added to it. |
| Project from Camera | Sets the texture coordinates from where the active camera sees each point, so a picture lands on the model as if projected from the camera. |
| Smooth Normals | Recomputes smooth shading. |

Layer > Mesh Recipe has ready-made recipes (Smooth, Split Faces, Grid of Copies, Project from Camera, Remove). `mesh.setGraph {layer, nodes}` sets any chain, `mesh.graph` reads it and `mesh.nodeKinds` lists the nodes. A procedural recipe can carry a `mesh` list, so saving and applying a recipe carries the mesh nodes with it.

## Render passes

Composition > Save Frame As > Render Passes (`render.aov`) writes 32-bit float OpenEXR files with, by default, every pass:

| Pass | Channels | Meaning |
| --- | --- | --- |
| Beauty | R, G, B, A | The frame, scene-linear. |
| Depth | Z | Camera-space depth of the frontmost 3D surface; 1e10 where there is none. |
| Normals | N.X, N.Y, N.Z | Camera-space surface normals, worked out from the depth. |
| Motion | motion.X, motion.Y | How far each pixel moves by the next frame, in pixels. Exact for 2D layers and 3D cards; optical flow for models. |
| Object ID | objectId, coverage | The frontmost layer's number and how much of the pixel it covers. The file's `formvfx/objectIds` attribute names the numbers. |
| Cryptomatte | CryptoObject00 to 02 | Six ranked layer IDs with their coverage, and a manifest of layer names, in the Cryptomatte layout. |

`frames: [first, last]` with `####` in the file name writes a sequence. Read the files back by importing them: Layer > Show Pass (`layer.aov`) adds the matching 3D Channel effect (depth, object ID, UV, normals, coverage), Vector Blur for motion (which now uses a motion pass when the footage has one), or Cryptomatte with an object picked by name. `comp.aovList` lists the passes a composition can write and those its EXR footage carries.

Live Link serves the same file at `/api/link/frame.exr?comp=...&time=...&pass=depth,objectId`.

## Render tiers

Composition > 3D Render Quality (`render.quality3d`) picks how the composition's 3D layers are drawn when it uses the advanced 3D renderer:

| Tier | What draws the 3D layers | Samples |
| --- | --- | --- |
| Draft | formvfx's own 3D renderer, fast enough to scrub. Every composition starts here, and projects from earlier versions open here, so they look as before. | none |
| Preview | FormShot's path tracer on the processor, denoised. | 16 in the viewer, 64 when rendering |
| Final | The same path tracer at full quality. | 256 |

The path tracer sees models, primitives and extrusions as meshes with their materials, and every other 3D layer (footage, solids, text, shapes) as a flat card with its picture; cards that accept lights are lit, the rest glow with their own picture. formvfx's spot, point and parallel lights become FormShot lights of matching strength (shadow diffusion sets their size, so shadows soften with it), ambient lights become an even environment, and with no lights at all a soft key light from the camera and a little ambient light stand in, as in Draft. Reflection and transparency settings in Material Options become metal-like reflection and transmission, so a reflective floor reflects and transparent layers stay see-through where they cross. 2D layers above and below composite as before. `samples`, `bounces` and `denoise` override the tier's defaults; the answer reports the last path-tracer error, if one happened.

## Compositions as textures

Layer > Material > Composition as Texture (`material.assignComposition {layer, source, slot}`) puts another composition's frame, at the layer's time, on a model, primitive or extrusion: `baseColor` is lit by the scene, `emission` shows the composition as it is. It works in every tier, and with Project from Camera in a mesh recipe a composition can be projected onto a model from the camera. A composition that already shows this one is refused, so nothing can texture itself.

## USD stages

File > Import > USD Stage (`file.importUsd`) reads `.usd`, `.usda`, `.usdc` and `.usdz` files. FormShot's reader supplies meshes, materials, same-file references, inherits and instancing; formvfx composes the rest before handing the stage over:

- sublayers, references to other files and payloads, loaded only from inside the stage's own folder (a path that leaves it is skipped with a note);
- variant selections, from the file or chosen on the stage layer (`layer.usdVariant`), in text (usda) layers;
- point instancers, expanded to copies of their prototypes;
- implicit shapes (cube, sphere, cylinder, cone, capsule, plane), turned into meshes;
- cameras, which become formvfx cameras with the same focal length and framing;
- lights: distant lights become parallel lights, sphere, rect, disk and cylinder lights point lights, and dome lights ambient light.

The stage is one 3D model layer, so it renders in every tier and takes mesh recipes and composition textures. `stage.prims` lists the prims, variant sets, cameras, lights and anything that was not read; `layer.usdPrim` hides or shows a prim and everything under it. Hiding prims or switching variants keeps the stage's size and place.

## Not yet

The path tracer runs on the processor only: FormShot's GPU tracer is not connected yet, and an orthographic camera falls back to Draft. Depth of field and motion blur in the path tracer are not wired. In USD, variant sets in binary (usdc) layers, animated attributes (time samples) and per-prim transforms or materials set from formvfx are not supported yet.

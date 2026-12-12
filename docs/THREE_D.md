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

## Not yet

The FormShot path tracer and its render tiers, and compositions as textures, are the next release. Until then 3D layers render with formvfx's own renderer, as before.

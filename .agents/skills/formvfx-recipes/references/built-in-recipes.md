# Built-in recipes

These ship inside formvfx. `recipe_list` shows them with the person's own library recipes (source `library`), which take precedence when a name repeats. Settings are the exposed names `recipe_apply` takes in `params`; colours take `"#rrggbb"` or `[r, g, b, a]` from 0 to 1; a choice takes its option text or its index. Ranges are the slider ranges; most numbers accept values past them.

"Replaces the layer" means the recipe starts from a Solid Colour or Transparent node and draws its own picture, so it suits a solid or a procedural layer. The others change the layer they sit on.

## Backgrounds and textures (replace the layer)

| Recipe | What it makes | Settings (type, default, range) |
| --- | --- | --- |
| Soft Gradient Background | A two-colour gradient for title cards and backdrops | Top Colour (colour, #1b2a4a); Bottom Colour (colour, #0a0d14); Shape (choice, Linear Ramp or Radial Ramp) |
| Energy Field | Glowing fractal noise in two colours; keyframe Evolution to animate | Scale (220, 20 to 600); Evolution (0); Dark Colour (#05060f); Bright Colour (#38c8ff); Glow (1.2, 0 to 4) |
| Cloudy Sky | Soft blue and white clouds | Cloud Size (420, 20 to 600); Drift (0); Sky (#3a78c8); Clouds (#f4f8ff) |
| Cell Texture | An organic cell pattern in two colours | Cell Size (60, 10 to 200); Evolution (0); Dark Colour (#101820); Bright Colour (#7fe3c4) |
| Checker Backdrop | A checkerboard over a solid colour | Base Colour (#22262e); Checker Colour (#2e333d); Size (pair, [64, 64]) |
| Shader Plasma | An animated GLSL plasma drawn on the graphics card | Scale (0.5, 0 to 1); Tint (colour, white) |

## Elements (replace the layer, meant to sit over footage)

| Recipe | What it makes | Settings |
| --- | --- | --- |
| Lightning Strike | A forked bolt on transparency | From (point, layer pixels; default a quarter in from the left); To (point); Glow Colour (colour, blue); Turbulence (1, 0 to 10) |

## Looks (change the layer)

| Recipe | What it does | Settings |
| --- | --- | --- |
| Film Look | Grain, a soft vignette and slight desaturation | Saturation (-18, -100 to 100); Grain (0.6, 0 to 10); Vignette (40, -100 to 100) |
| Retro Scanlines | Scanlines, noise and a soft glow, for screens | Line Spacing (4, 1 to 40); Line Darkness (45, 0 to 100); Noise (8, 0 to 100); Glow (0.6, 0 to 4) |
| Neon Glow | A strong two-layer glow on bright parts | Inner Radius (8, 0 to 200); Outer Radius (60, 0 to 200); Intensity (0.8, 0 to 4) |
| Duotone | Two colours, shadows and highlights | Shadows (#2b0f54); Highlights (#ff9e64) |
| Glowing Edges | Only the edges, glowing | Glow Radius (20, 0 to 200); Glow (1.4, 0 to 4) |
| Poster Pop | Fewer, punchier colours | Levels (6, 2 to 32); Saturation (35, -100 to 100); Contrast (20, -100 to 100) |
| Glow Over Original | A blurred, brightened copy screened over the untouched layer | Bloom Size (30, 0 to 50); Bloom Strength (0.5, -5 to 5); Amount (70, 0 to 100) |
| Vignette | Darkened corners | Amount (60, -100 to 100) |

## Distortions and reveals (change the layer)

| Recipe | What it does | Settings |
| --- | --- | --- |
| Heat Haze | A rippling shimmer, as above hot ground | Amount (12, -200 to 200); Size (40, 2 to 400); Evolution (0) |
| Wavy Distortion | Waves running through the layer | Height (12, -100 to 100); Width (80, 1 to 1000); Speed (1, -10 to 10) |
| Kaleidoscope | The layer mirrored around a centre | Size (20, 0 to 100); Rotation (0) |
| Noise Displace | Pushed around by fractal noise made inside the recipe, no second layer needed | Horizontal (30, -200 to 200); Vertical (30, -200 to 200); Noise Size (300, 20 to 600); Evolution (0) |
| Noise Reveal | Seen only where noise is bright; keyframe Threshold to dissolve in or out | Threshold (0, -150 to 150); Noise Size (160, 20 to 600) |
| Mosaic Tiles | Large tiles with a grid over them | Columns (24, 1 to 200); Rows (14, 1 to 200) |

## Animating a setting after applying

Evolution, Drift, Threshold and similar settings are still node parameters. After `recipe_apply`, `proc_graph {layer}` lists the nodes with their parameter ids; keyframe them with `set_keyframes` on the path `get_layer` shows for that node, or set an expression such as `time * 40` on Evolution for steady motion.

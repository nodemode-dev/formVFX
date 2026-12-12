# Effect plug-ins

formvfx loads effect plug-ins written as WebAssembly modules. A plug-in is one `.wasm` (or `.wat`) file that describes its effect and its parameters as JSON and processes the layer's pixels in place. It runs in a sandbox: it can see only the buffers formvfx hands it, has no file or network access, is limited to 2 GB of memory, and is stopped when it runs for too long, so a faulty plug-in cannot hang or crash formvfx. formvfx also loads OpenFX plug-ins (below), the open standard that every OpenFX host shares. Plug-ins built against a proprietary host SDK are native code for that host and do not load.

## Installing

- Put the file in the Plug-ins folder (`~/.formvfx/Plug-ins`, or `$FORMVFX_DATA/Plug-ins`); every plug-in there loads when formvfx starts.
- Or choose Effect > Load Plug-in... (`effect.plugins.load {path, install?}`); `install: true` copies it into the Plug-ins folder.
- `effect.plugins.list` shows what loaded, the parameters of each and any errors; `effect.plugins.reload` loads the folder again.

A loaded plug-in appears in the Effect menu and Effects & Presets under its category (Plug-ins by default) and is applied, keyframed, saved and rendered like any built-in effect. Its id is `plugin.` followed by the id it declares. A project that uses a plug-in which is not loaded opens normally; the effect is listed by File > Dependencies > Find Missing Effects and is skipped in renders until the plug-in is loaded.

## The ABI (version 1)

The module exports its linear memory as `memory` and these functions:

| Export | Signature | Does |
| --- | --- | --- |
| `fvx_abi` | `() -> i32` | optional; returns 1 |
| `fvx_describe` | `() -> i64` | the description JSON: pointer in the high 32 bits, byte length in the low 32 bits |
| `fvx_alloc` | `(size: i32) -> i32` | returns a pointer to `size` writable bytes |
| `fvx_render` | `(px: i32, w: i32, h: i32, params: i32, len: i32, time: f64) -> i32` | processes the image in place; returns 0 on success |

It may import `env.fvx_log(ptr: i32, len: i32)` to write a UTF-8 line, which the engine prints to its standard error prefixed with the plug-in's id. A render that traps, runs out of time or returns non-zero leaves the layer as it was and is reported by `effect.plugins.list` until the next good render. A fresh instance is made for every render, so a plug-in keeps no state between frames.

### The description

```json
{
  "id": "acme.radialTint",
  "name": "Radial Tint",
  "category": "Acme",
  "vendor": "Acme",
  "version": "1.0.0",
  "params": [
    {"id": "amount", "name": "Amount", "type": "slider", "min": 0, "max": 100, "default": 50, "decimals": 1},
    {"id": "color", "name": "Color", "type": "color", "default": [1, 0.5, 0]},
    {"id": "center", "name": "Center", "type": "point", "default": [0, 0]},
    {"id": "angle", "name": "Angle", "type": "angle", "default": 0},
    {"id": "invert", "name": "Invert", "type": "checkbox", "default": false},
    {"id": "mode", "name": "Mode", "type": "popup", "options": ["Soft", "Hard"], "default": 0},
    {"id": "source", "name": "Source Layer", "type": "layer"}
  ]
}
```

`id` is letters, digits, dots, dashes and underscores. A `name` may not repeat a built-in effect's name. Parameter ids may not contain `/` and may not be `plugin`. Slider parameters also take `sliderMin` and `sliderMax`.

### Rendering

`px` points at `w * h` pixels of four little-endian 32-bit floats each, red, green, blue and alpha, premultiplied by alpha, in the project's working colour space (values above 1.0 are kept in 32 bpc projects). The plug-in writes its result into the same buffer.

`params` points at `len` bytes of JSON:

```json
{"time": 1.25, "scale": 0.5, "origin": [0, 0], "layerSize": [1920, 1080], "fps": 24, "values": {"amount": 50, "color": [1, 0.5, 0, 1], "center": [960, 540], "invert": false}}
```

`time` is the layer time in seconds. Point parameters are in layer pixels; the buffer covers the layer at `scale` (0.5 for a half-resolution preview) starting at `origin`, so a point lands at `((x - origin[0]) * scale, (y - origin[1]) * scale)` in the buffer. Lengths in layer pixels are multiplied by `scale` the same way. Colours are `[r, g, b, a]` from 0 to 1, angles are degrees, checkboxes are booleans and popups are 0-based indices.

## Example

`native/plugins/radial-tint` is a complete plug-in in Rust with no dependencies. Build it with:

```bash
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown --manifest-path native/plugins/radial-tint/Cargo.toml
```

and load `native/plugins/radial-tint/target/wasm32-unknown-unknown/release/radial_tint.wasm`. Any language that compiles to WebAssembly works; a plug-in can also be written by hand in the text format (`.wat`).

## OpenFX plug-ins

formvfx is also an OpenFX host (API 1.4, image effects), so effects built for other OpenFX hosts load as they are.

- **Where it looks.** `.ofx.bundle` folders in the Plug-ins folder, in every folder of `OFX_PLUGIN_PATH`, and in the system OpenFX folder (`/usr/OFX/Plugins` on Linux, `/Library/OFX/Plugins` on macOS, `Common Files\OFX\Plugins` on Windows), each searched two folders deep. The binary is read from `Contents/Linux-x86-64`, `Contents/MacOS` or `Contents/Win64`. Effect > Load Plug-in... takes a bundle (or the `.ofx` inside it); `install: true` copies the whole bundle into the Plug-ins folder.
- **The bundle's own libraries.** When the binary needs a shared library the system cannot find, formvfx looks for it, and for what that library needs in turn, beside the binary, in the bundle's `Libraries` (and `Contents/Libraries`, `Contents/Frameworks`) folder, in `lib` folders up to six levels above the bundle, in Preferences > Plug-ins > Plug-in Library Folders (`plugins.ofxLibraryFolders`), and in the `lib` folder of any installed program that ships its own OpenFX folder (`Plugins/OFX`, under `/opt`, `/usr/local`, your home folder, `~/Applications`, `~/Programs`, `~/Downloads`, `~/.local/share`, `~/opt`, and Flatpak apps). This matters for bundles copied out of another program: some keep their libraries as links into that program's own `lib` folder, which no longer resolve once the bundle is moved. When a library is found nowhere, the error names it and says where to point formvfx. On Windows, the DLLs beside the `.ofx` are found as well.
- **What loads.** Image effects in the filter, general or generator context, with RGBA images at 32-bit float (16 and 8-bit plug-ins get the image converted, which clips values outside 0 to 1). Each plug-in's effects appear under OpenFX and the plug-in's grouping; ids are `ofx.` followed by the plug-in identifier. A name that repeats a built-in effect gets "(OFX)" after it. File readers and writers (plug-ins that offer the reader or writer context) are not loaded as effects; formvfx imports and renders files itself.
- **Parameters.** Double, integer, boolean, choice, RGB and RGBA, 2D and 3D, string and XY point parameters become effect properties that keyframe and save like any other. Point parameters follow the layer (OpenFX's origin is the bottom left; formvfx converts both ways, normalised points included). Groups, pages, push buttons, custom and parametric parameters are kept for the plug-in but not shown; secret parameters are not shown.
- **Suites.** Property, image effect, parameter, memory, multithread (with recursive mutexes), message, interact, draw and OpenGL render suites. Custom parameter interacts, timeline and progress suites and CUDA, OpenCL and Metal rendering are not offered, and plug-ins are told so through the host properties. A plug-in that refuses to load for that reason (OpenFX status 4, missing host feature) is reported with what it needed: OpenGL rendering on a computer where formvfx could not open an OpenGL context, CUDA, OpenCL or Metal rendering, the suites it asked for, or the host properties it read that formvfx does not set.
- **Versions.** A bundle, or two bundles, can carry one plug-in identifier at several versions. Every version stays loaded, and the effect list shows the plug-in once, at its newest version (`effect.plugins.list` gives `version` and all `versions`). A new effect records the major version it was made with; a saved project reopens with the plug-in of that major version and its newest minor version, as the OpenFX reference asks of hosts, so a new major version of a plug-in does not change projects made with the old one. When that major version is no longer installed, the effect says which version it needs and renders the layer without it. Projects from 0.66.0 and earlier record no version and use the newest.
- **OpenGL.** formvfx opens an offscreen OpenGL context for each render thread: EGL on Linux (surfaceless where the driver offers it, otherwise a small pbuffer), CGL on macOS and WGL with a hidden window on Windows, from the system's own libraries at run time. Only then does it tell plug-ins it supports OpenGL rendering. A plug-in that needs OpenGL renders with it: the source is uploaded as a 32-bit float texture, the output texture is bound as the render target before the render action and read back after, and the plug-in gets OpenGL Context Attached once per instance and context. A plug-in that also renders on the processor and fails its OpenGL render (status 1001 or 1002) is rendered again without it. Preferences > Plug-ins > OpenGL Plug-ins (`plugins.ofxOpenGL`) chooses: only when a plug-in needs it (`auto`, the default), whenever a plug-in offers it (`prefer`), or never (`off`). `effect.plugins.list` reports what each plug-in last rendered with (`renderedWith`: `cpu` or `opengl`). OpenGL is deprecated on macOS but still present.
- **Images.** Images are handed over bottom row first with a positive row stride, as most hosts do, in buffers aligned to 64 bytes, so plug-ins that assume either (SIMD code with aligned loads, loops that ignore the row stride) read and write inside the image.
- **Overlays.** A plug-in that offers an overlay through the draw suite (`kOfxImageEffectPluginPropOverlayInteractV2`) draws it in the Composition viewer over the selected layer: lines, strips, loops, rectangles, polygons, ellipses and text, in its colours, widths and dash patterns, at the right size on screen at any zoom. Pressing on it, dragging and releasing go to the plug-in as pen events; the values it changes land on the effect's properties as one undoable step per drag, so they keyframe like any other change (`effect.ofxOverlay`). Overlays that draw with OpenGL calls (`OverlayInteractV1`) are not shown, because the viewer has no OpenGL context to give them. Overlays get the display's pixel scale (`OfxInteractPropPixelScale`) and draw in canonical coordinates; on a 2x display that has not yet been checked by hand.
- **Rendering.** Instances are kept and reused across frames (up to one per processor core for each plug-in); when an effect's values differ from what an instance last rendered with, it gets Begin Instance Changed, Instance Changed for each changed parameter and End Instance Changed first, as when someone edits a parameter. Each frame asks Is Identity (an effect that leaves its source untouched is skipped), then renders on the layer's full buffer at the preview scale inside a begin and end sequence. A plug-in that grows its image (its region of definition is larger than its source, as for a drop shadow or a shift) gets a larger buffer. A plug-in can fetch its source at other frames (temporal access): formvfx renders the layer at that time up to this effect. Render-unsafe and single-instance plug-ins render one frame at a time.
- **Safety.** Unlike WebAssembly plug-ins, OpenFX plug-ins are native code inside the engine, as in every OpenFX host: a faulty one can stop formvfx. formvfx guards the three moments where that happens most:
  - *Loading.* Before a bundle is loaded into the engine, it is loaded and described in a separate process (the engine program started with `--ofx-describe`), a few bundles at a time, with a time limit (Preferences > Plug-ins > Load Time Limit, `plugins.ofxLoadSeconds`, 30 seconds by default). A bundle that crashes there or takes longer is not loaded: it is listed with the reason in `effect.plugins.list`, and formvfx starts without it. The result is remembered in `.ofx-described` in the Plug-ins folder by the bundle's path, binary size and date and the Plug-in Library Folders setting, so later starts do not repeat it. The in-engine load then runs on a worker thread with the same limit, so a bundle that passed but hangs anyway is left behind, skipped at the next start, and formvfx carries on. Load Plug-in loads a bundle again on purpose.
  - *The first render.* Before a plug-in renders inside the engine for the first time, formvfx renders two test frames with it in a separate process (`--ofx-probe`, at most 90 seconds). If that process dies (a segmentation fault, an illegal instruction from a processor feature the computer lacks, an abort), that plug-in is not run: its layer shows the image without the effect and the reason is reported. Only that plug-in is held back, not the rest of its bundle. A plug-in that passes is remembered in `.ofx-probed`, so the test runs once per plug-in version.
  - *Startup and reloads.* Plug-in folders are scanned one at a time, so reloads asked for together load each bundle once.
  - A plug-in that passes these tests and crashes later, on other settings or frames, is not caught; the Check Plug-ins command below helps find it before it is relied on.
- **Built for a newer system.** A Linux bundle built against a newer C library than the computer has (for example `GLIBC_2.43` on a system with 2.39) is reported as such, with both versions, instead of the loader's raw message.
- **Checking plug-ins.** `effect.plugins.check` (Check Plug-ins in Window > Extensions, `./formvfx plugins check [PLUGIN]` from a shell) renders every loaded plug-in, each in its own process with a time limit (`plugins.ofxCheckSeconds`, 120 seconds by default): at 320 x 180, at 1920 x 1080 and at 640 x 360 at half render scale, then once more with each parameter moved. It reports, for each plug-in, any error, whether the output is finite and not all black, whether it changed its input, how long each render took, and which parameters change the picture. It runs in the background; `effect.plugins.checkStatus` reports progress and results. A plug-in that crashes or hangs during the check is reported and cannot stop formvfx.

The variadic parameter calls (`paramGetValue` and the rest) are implemented for the System V x86-64, Windows x64 and AArch64 calling conventions, including Apple's, where variadic arguments go on the stack; only Linux x86-64 has been run so far.

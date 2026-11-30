# formvfx notices

formvfx is licensed under the Apache License 2.0 (`LICENSE`). It includes or depends on the following work. This file is the human list, with the reason each component is there; the full licence texts (copyright lines, conditions and disclaimers) of everything that ships are in `THIRD-PARTY-NOTICES.txt`, written by `python3 setup/notices.py` and checked in CI by `setup/notices.py --check`. The installers carry it beside `LICENSE` and this file, the engine carries it too, and the app shows it under About FormVFX, Third-party notices. A few published crates carry no licence file of their own; their texts are kept in `setup/licence_texts/crate/<name>-<version>/`, taken from the crate's repository at the published commit or, where none exists upstream, reconstructed from the SPDX text, and each folder's `SOURCE.txt` says which.

| Component | Use | License |
| --- | --- | --- |
| wgpu, naga and their backends | GPU rendering on Metal, Vulkan, DirectX 12 and OpenGL in `native/fvx-core` | MIT OR Apache-2.0 |
| rayon | parallel loops in `native/fvx-core` | MIT OR Apache-2.0 |
| tiny-skia | path filling, stroking and gradients in `native/fvx-core` | BSD-3-Clause |
| kurbo | Bezier arc length and subdivision (Trim Paths) in `native/fvx-core` | MIT OR Apache-2.0 |
| rustybuzz, ttf-parser, fontdb | text shaping, glyph outlines and system font lookup in `native/fvx-core` | MIT, MIT OR Apache-2.0 |
| image, parking_lot, serde, serde_json | image files, locks and project files in `native/fvx-core` | MIT OR Apache-2.0 |
| fancy-regex, regex-automata, regex-syntax, aho-corasick, bit-set, bit-vec | regular expressions in expressions and scripts in `native/fvx-core` | MIT, MIT OR Apache-2.0, Unlicense OR MIT |
| i_overlay, i_float, i_shape, i_tree, i_key_sort | polygon boolean operations and offsets (Merge Paths, Offset Paths) in `native/fvx-core` | MIT OR Apache-2.0, MIT |
| usvg, svgtypes, roxmltree, simplecss, data-url, float-cmp, imagesize, pico-args, siphasher | SVG reading (SVG footage, paste as shapes) in `native/fvx-core` | MIT OR Apache-2.0, MIT |
| exr, half, lebe, bit_field, zune-inflate | OpenEXR reading and writing (EXR footage, sequences, layered frames) in `native/fvx-core` | BSD-3-Clause, MIT OR Apache-2.0 |
| hayro, hayro-syntax, hayro-interpret and their decoders, vello_cpu, skrifa, read-fonts, pic-scale, moxcms | PDF and .ai page rendering in `native/fvx-core` | Apache-2.0 OR MIT, MIT OR Apache-2.0, BSD-3-Clause OR Apache-2.0 |
| Foxit standard fonts (through hayro-interpret, from PDFium; Copyright 2014 PDFium Authors, original code Copyright 2014 Foxit Software Inc.) | the 14 standard PDF fonts | BSD-3-Clause |
| CGATS001Compat and LAB ICC profiles (through hayro-interpret) | CMYK and Lab colour in PDF pages | CC0-1.0 |
| miniz_oxide, brotli-decompressor | zip data in PSD documents and `.lottie` archives; PDF streams | MIT OR Zlib OR Apache-2.0, BSD-3-Clause/MIT |
| FFmpeg 7.1.5 and ffprobe (not bundled: an installed FFmpeg is used as before, and when none is found the engine downloads the LGPL build from the nodemode-dev/formai-binaries release on first run (builds made before the rename use the older name, nodemode-dev/formcut-binaries, which keeps working and is tried second), checks every file's SHA-256 against `backend/app/ffmpeg_record.py`, and runs it as a separate program) | video and audio decoding and movie encoding in `native/fvx-core` | LGPL-2.1-or-later for the downloaded build (`--disable-gpl --disable-nonfree`; libopus and libvpx BSD-3-Clause; source attached to the release); an installed one keeps its distributor's licence |
| SAM 2.1 tiny weights (`sam2.1_hiera_tiny.pt`), by Meta (not bundled: downloaded on request from `dl.fbaipublicfiles.com` and checked against their SHA-256) | roto and Object Matte segmentation with a memory of earlier frames, run by formvfx's own implementation | Apache-2.0 (the SAM 2 repository states that its model checkpoints are licensed under Apache 2.0) |
| MobileSAM weights, by Chaoning Zhang et al. (not bundled: downloaded on request and checked against their SHA-256) | Roto Paint and Object Matte segmentation, run by formvfx's own implementation | Apache-2.0 |
| MediaPipe Face Landmarker (BlazeFace short-range detector and Face Mesh V2), by Google (not bundled: downloaded on request and checked against its SHA-256) | face tracking, run by formvfx's own TensorFlow Lite interpreter | Apache-2.0 |
| wasmi, wasmi_core, wasmi_ir, wasmi_collections, wasmparser, wat, wast, wasm-encoder, spin, libm, string-interner, hashbrown, foldhash, bumpalo, leb128fmt, unicode-width | the WebAssembly runtime for effect plug-ins in `native/fvx-core` | MIT OR Apache-2.0, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT, MIT, Zlib |
| libloading | loading OpenFX plug-in binaries in `native/fvx-core` | ISC |
| OpenFX image effect API, by the OpenFX project (the suite layouts and property names from its published headers, declared again in Rust; no header is shipped) | the OpenFX host in `native/fvx-core/src/effects/ofx.rs` | BSD-3-Clause |
| Demo footage and photos in `demo/assets/media` (three Pexels videos and two Pexels photos, by Lachlan Ross, Taryn Elliott, Dahlia E. Akhaine, Miro Alt and James Collington; resized and re-encoded) | the browser demo's Coastline project; per-file sources and licences in `demo/CREDITS.md` | Pexels License |
| Keying demo media in `demos/keying/assets/media` (one Pexels green-screen video by Towfiqu barbhuiya, re-encoded; roto outlines and track points derived from it) | the browser demo's Keying Lab project; per-file sources and licences in `demos/keying/CREDITS.md` | Pexels License |
| Motion demo media in `demos/motion/assets/media` (one Pexels video by Alexander Lutkov and three Pexels photos by Jean-Daniel Francoeur, Diana and Miguel A. Padrinan; resized and re-encoded) | the browser demo's Spring Architecture Week project; per-file sources and licences in `demos/motion/CREDITS.md` | Pexels License |
| The same demo media as plain files in `frontend/public/demos/coastline`, `frontend/public/demos/keying` and `frontend/public/demos/motion` (written from the packs above by `scripts/extract_demo_media.mjs`, byte for byte; the keying demo reads `dusk-shore.webm` from the coastline folder) | the in-app demos (Start > Demos, Help > Demos); per-file sources and licences in `demo/CREDITS.md`, `demos/keying/CREDITS.md` and `demos/motion/CREDITS.md` | Pexels License |
| formvis design system (NodeMode Studio Dark tokens, shell, panel and dialog styles, theme, DOM, dialog and toast helpers) | `frontend/src/styles`, `frontend/src/ui` | Apache-2.0 |
| Remix Icon paths in `frontend/src/ui/icons.ts` (via formvis) | inline SVG icons | Apache-2.0 |
| Form Extension Contract kit, Apache-2.0, nodemode (`host-bridge.ts`, `formext_host.py`, unchanged) | `frontend/src/formext/host-bridge.ts`, `backend/app/services/formext_host.py`: the Form extension host (API 1) | Apache-2.0 |
| Inter and JetBrains Mono (`@fontsource`) | interface fonts | SIL Open Font License 1.1 |
| xterm.js and its fit addon | the embedded terminal | MIT |
| PyO3, maturin | the Python extension | MIT OR Apache-2.0 |
| FastAPI, Starlette, Uvicorn, python-multipart | the engine service | MIT (FastAPI), BSD-3-Clause (Starlette, Uvicorn), Apache-2.0 (python-multipart) |
| pywinpty (Windows only) | the terminal on Windows | MIT |
| Vite, TypeScript, Tauri API and plugins | build and desktop | MIT, Apache-2.0 |
| pytest 9.1.1 (with iniconfig, packaging, pluggy, pygments) and httpx 0.28.1 | runs `backend/tests` in CI (`backend/requirements-test.txt`); development only, never installed in the app | MIT (pytest, iniconfig, pluggy), Apache-2.0 OR BSD-2-Clause (packaging), BSD-2-Clause (pygments), BSD-3-Clause (httpx) |
| Playwright for Python 1.63.0 (with its Chromium) | runs `frontend/tests/window` (the window smoke) in CI; development only, never installed in the app | Apache-2.0 |

## Python packages frozen into the engine

The engine is frozen with PyInstaller `--onefile` (`setup/freeze_backend`). These packages are installed in `backend/venv` from `backend/requirements.txt` (`backend/requirements_macos.txt` on macOS) and are collected by the freeze, directly or as dependencies of fastapi and uvicorn[standard]; each licence is read from the package's metadata. `THIRD-PARTY-NOTICES.txt` names the version and the platforms of each. "Frozen in" is inferred from the freeze flags and imports, not from a built bundle. maturin is a build tool and is not frozen.

| Package | Licence |
| --- | --- |
| CPython runtime and standard library | PSF-2.0 |
| typing_extensions | PSF-2.0 |
| PyInstaller 6.22.3 (its bootloader is the executable stub of the frozen engine) | GPL-2.0-or-later with the PyInstaller exception that permits distributing the frozen program under another licence (PyPI metadata for 6.22.3) |
| pydantic, pydantic_core, annotated-types, annotated-doc, typing-inspection, anyio, h11, httptools, PyYAML, watchfiles | MIT |
| opentelemetry-api (a dependency of fastapi) | Apache-2.0 |
| cryptography (Linux, through SecretStorage) | Apache-2.0 OR BSD-3-Clause |
| cffi (Linux, through cryptography) | MIT-0 |
| pycparser (Linux, through cffi) | BSD-3-Clause |
| uvloop | MIT or Apache-2.0 |
| click, idna, python-dotenv, websockets | BSD-3-Clause |
| keyring 25.7.0 (keeps the key that seals the agent allow list in the system keychain), jaraco.classes, jaraco.context, jaraco.functools, more-itertools, jeepney (Linux) | MIT |
| SecretStorage (Linux), pywin32-ctypes (Windows), keychain access for keyring | BSD-3-Clause |
| pywinpty 3.0.5 (Windows) | MIT |
| fvx-core (formvfx's own compositing engine) | Apache-2.0 |

certifi is not installed in the engine's environment and is not frozen.

## Desktop shell: crates under other licences

Tauri links these crates unedited (no `[patch]` and no vendored copy):

| Crate | Licence | Why it is there |
| --- | --- | --- |
| cssparser, cssparser-macros, selectors, dtoa-short, option-ext | MPL-2.0 | Tauri's HTML handling (tauri-utils); used unmodified, source at crates.io |
| ring | Apache-2.0 AND ISC | TLS for the updater (rustls) |
| webpki-root-certs | CDLA-Permissive-2.0 | root certificates for the updater's TLS |
| r-efi | MIT OR Apache-2.0 OR LGPL-2.1-or-later | used under MIT |

The Linux AppImage also carries the build machine's WebKitGTK, GTK and GLib (LGPL-2.1-or-later) as separate shared libraries.

## Trademarks and other products' files

formvfx names no other product or company (`setup/lint_text.py` holds that); file formats are named by their extension. Any product names a person may associate with those formats are the trademarks of their owners, and formvfx is not affiliated with or endorsed by any of them. It opens the user's own `.aep` projects, `.mogrt` templates and `.ffx` presets with its own readers, runs scripts and CEP extension panels against interfaces it implements itself (the `CSInterface` shim in `backend/app/routers/extensions.py` is formvfx's code), and contains no other vendor's code, presets, templates or sample media.

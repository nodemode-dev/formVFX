# Changelog

## 0.66.0

### Added

- Interpolation modes Catmull-Rom, Cubic Spline, Horizontal, Broken Tangents and custom tangents (`keys.interpolation`), in the Timeline keyframe menu under More Interpolation.
- Named easing presets: Sine, Quad, Cubic, Quart, Quint, Expo, Circ, Back, Elastic and Bounce, each In, Out or In and Out, with strength and, for Back and Elastic, overshoot (`keys.easingPreset`, `keys.easingInfo`). Animation > Easing Presets and the keyframe menu. A preset saves with the project and exports to Lottie as a key per frame.
- Plug-in Library Folders in Preferences, Plug-ins: where OpenFX bundles find libraries that are not inside them.
- `./formvfx agents install` and the Agents panel set Grok up for your account (`~/.grok/config.toml` and `~/.grok/skills`); the panel also gains Set up Antigravity.

### Fixed

- OpenFX bundles copied out of another program's folder load again: libraries they link into that program's `lib` folder are found there, beside the bundle, or in the new preference, and a library found nowhere is named in the error.
- An OpenFX plug-in that crashes on its first render no longer stops formvfx: the first render is tried in a separate process, and a plug-in that dies there is refused with the reason and skipped at the next start.
- OpenFX images go to plug-ins bottom row first, with a positive row stride, in 64-byte aligned memory, which plug-ins with aligned SIMD loops or that ignore the stride expect.
- A plug-in that refuses to load with status 4 now says what it needed, such as OpenGL rendering, which formvfx does not host yet.

## 0.65.0

### Added

- Grok (Grok Build's `grok` program) is the fifth agent program: a dock tab with its own MCP entry, Start Grok in the Window menu and the Agent button's menu, and the finder knows its install folders.
- An Install button for each agent program that is not on the computer, in the dock's More agents row and in Claude Code's note, and Install commands for all five in the command palette. One click runs the maker's own installer for this system in a terminal tab with the command shown, and the program opens when the install ends.
- The dock opens on Claude Code when it is installed (shared dock module 2.3.0; shared finder 1.2.0).
- Interface size: 75, 90, 100, 110, 125 and 150% or a custom value from 50 to 200% in Preferences, Interface; Zoom In, Zoom Out and Actual Size under View, Interface Size, in the command palette and on Ctrl or Cmd with + - 0. The desktop app uses the window's own page zoom and applies the saved size before the window paints.
- 26 themes: FORM-DARK and the light Paper, Mist, Sage and Blossom are new. New users start on FORM-DARK with the FormVFX accent. Existing users keep their saved theme and accent and can switch at any time; themes no longer offered stay exactly as they were for anyone who chose them.
- Text on the accent colour turns black or white by contrast, so buttons, chips and highlights stay readable with any accent.
- Linux AppImage: FormVFX adds itself to the applications menu with its icons on first start, says so once with a Remove button, and Preferences, General can turn it off at any time.
- The Home side panel opens with the FormVFX mark, its name and "by nodemode.ai".

### Fixed

- Linux AppImage no longer crashes at start on Wayland desktops; it uses the system's Wayland libraries when present; FORMVFX_BUNDLED_WAYLAND=1 keeps the AppImage's own copies; deb, rpm and Flatpak are not affected.
- Windows: Claude Code and Chat start when `claude` is a batch file: the system note goes through a file, paths with spaces fall back to short or relative names, and a first prompt the command interpreter would refuse is typed into the tab when it is ready.
- Chat sends your message to Claude Code on standard input, never as a command-line word, so quotes, `&`, `%` and brackets arrive as typed.
- Windows: the Terminal tab starts your shell when COMSPEC is quoted or missing.
- Windows: the installer ends a running engine before it replaces or removes its files.
- AMOLED Black is true black on every surface.
- Start Antigravity is translated in all 23 languages.

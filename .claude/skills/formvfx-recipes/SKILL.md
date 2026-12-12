---
name: formvfx-recipes
description: Build looks and generated pictures in formvfx as procedural recipes, graphs of nodes that sit on a layer as one effect and are applied by name. Use whenever the person wants a backdrop, texture, noise field, sky, lightning, film look, glow, duotone, scanlines, heat haze, kaleidoscope, displacement, a reveal, a GLSL shader, or any look that would take several stacked effects; when they say recipe, procedural, node graph, procedural layer, shader node or recipe library; when a mask, shape, text or any property should wiggle, follow audio or a data table, or be driven by an operator; when recipe_list, recipe_apply, recipe_build, recipe_validate, recipe_save, proc_bind, proc_graph or proc_preview tools are available; or when they want a look saved, reused, shared or applied to many layers. Prefer it to stacking effects one call at a time. Not for keyframing, text, 3D or rendering on their own (use formvfx-harness), and not for formvfx's source code (use formvfx-skillset).
---

# formvfx recipes

A recipe is a small graph of effects that lives on a layer as one group in Effect Controls. Its steps are nodes; links carry one node's picture into another node's input. One `recipe_apply` call with a name and a few values puts a finished look on a layer, where building the same look effect by effect takes a dozen calls and a dozen chances to get a parameter id wrong. That is why this skill exists: recipes are the cheap, reliable lane for looks.

The formvfx MCP server and the formvfx-harness skill supply the session basics (`status`, `render_frame`, `contact_sheet`, batches). This skill covers only recipes and their nodes.

## The decision, in order

1. **A library recipe fits.** `recipe_list` (optionally with `search` or `tag`), then `recipe_describe` for its exposed settings, then `recipe_apply {recipe, layer, params}`. Load `sub-skills/library-and-apply/SUB-SKILL.md`.
2. **Nothing fits, but you can say the graph.** Send the whole graph once with `recipe_build`. It is checked first and applied only when every part is valid; otherwise every problem comes back in one answer. Load `sub-skills/building-graphs/SUB-SKILL.md`.
3. **The look needs custom pixels** (a pattern no effect makes, a specific shader the person pasted). Use a GLSL Shader node. Load `sub-skills/shader-nodes/SUB-SKILL.md`.
4. **A setting should move by itself, follow audio or data, or a mask, shape or text property should be driven procedurally.** Use value nodes and binds, or `proc_bind` on the property. Load `sub-skills/node-catalogue/SUB-SKILL.md`.
5. **A recipe is already on the layer and needs changing.** Edit it in place with the `proc.*` commands rather than rebuilding it. Load `sub-skills/editing-graphs/SUB-SKILL.md`.
6. **The person will want it again.** Save it with `recipe_save`. Covered in `library-and-apply`.

## Routing

| The job involves | Load |
| --- | --- |
| Finding, describing, applying or saving recipes; procedural layers; applying one look to many layers | `sub-skills/library-and-apply/SUB-SKILL.md` |
| A new graph: node list, links, second inputs, exposed settings, validation errors | `sub-skills/building-graphs/SUB-SKILL.md` |
| GLSL Shader nodes: writing, porting, compile errors, inputs, parameters | `sub-skills/shader-nodes/SUB-SKILL.md` |
| Changing a recipe on a layer: add, remove, connect, expose, preview a node, export, compare | `sub-skills/editing-graphs/SUB-SKILL.md` |
| Typed sockets, value nodes (numbers, colours, points, paths), audio and table sources, binds, and operators on masks, shapes, text and other properties | `sub-skills/node-catalogue/SUB-SKILL.md` |
| Keeping calls and answers small: read small first, validate before build, reuse before rebuild, cheap previews | `sub-skills/token-lean/SUB-SKILL.md` |

## Rules that hold everywhere

- **Look before you claim.** `proc_preview` shows one node or the whole recipe on the layer alone, small and cheap; `render_frame` shows it in the composition. Check every recipe you apply or build before describing the result.
- **Names, not guesses.** Recipe names come from `recipe_list`, exposed setting names from `recipe_describe`, node kinds and their parameters from `proc.nodeKinds` or `list_effects` with detail. A failed call names what was wrong; read it and fix that.
- **One recipe, one undo step.** `recipe_apply`, `recipe_build` and each `proc.*` edit are single steps the person can undo.
- **Node settings are ordinary properties.** Each node shows in Effect Controls under the recipe and can be keyframed or driven by an expression like any effect parameter. Animate with `set_keyframes` on the paths `proc_graph` and `get_layer` report.
- **Recipes are not the build recipes.** The harness's `recipes` sub-skill holds tool sequences for deliverables such as a lower third; this skill is about procedural recipe graphs.

## References

| File | What it holds |
| --- | --- |
| `references/built-in-recipes.md` | The 21 built-in recipes with descriptions and every exposed setting's type, default and range |
| `references/recipe-format.md` | The `.fvxrecipe` and `recipe_build` JSON shape, field by field, with the validation rules |

---
name: token-lean
description: Patterns that keep recipe work small in calls and answers in formvfx, covering reading compact lists before detail, validating before building, reusing library recipes before rebuilding, cheap node previews and thumbnails, binding instead of keyframing, and batching. Use before any multi-step recipe job or in a long conversation.
---

# Token-lean recipe work

Load this before any recipe job with more than one or two steps, or when the conversation is long. Every rule here trades a large answer for a small one without losing anything the next step needs.

## Read small first

- `recipe_list` answers one line per recipe. Read it, pick, then `recipe_describe` the one you picked. Never describe every recipe to choose.
- `proc.nodeKinds {search}` and `proc.valueKinds` are filtered lists; search for the effect you mean rather than reading all of them.
- `proc_graph` returns current parameter values for every node. When only the shape of the graph matters, the `nodes` and `links` fields are enough; do not repeat the values back.

## Check before you change

- `recipe_validate` costs one call and reports every problem at once, socket types included. Run it on anything you wrote by hand before `recipe_build`, and fix all the problems in one pass.
- A failed `recipe_build` applies nothing and lists every problem; resend the corrected recipe once rather than repairing node by node with `proc.*` calls.

## Reuse before you rebuild

- A library recipe with exposed settings is one `recipe_apply` call. Building the same look by hand is a dozen calls.
- When a look works, `recipe_save` it with a description that says what it looks like; the next request is then one call.
- To change a recipe already on a layer, `proc.set` the one node or exposed setting. Removing and rebuilding the recipe costs the whole graph again.

## Look cheaply

- `proc_preview {node, max_size: 224}` shows one node alone at a small size. Prefer it to `render_frame` while building.
- `recipe.thumbnail {recipe}` shows a library recipe on a test picture without touching the project: use it to choose between two recipes instead of applying both.
- Render the full frame once, at the end, to confirm.

## Bind instead of keyframing

A value node bound to a setting is one small object in the recipe. Keyframing the same motion is a list of keys that grows with the length of the shot and has to be resent to change it. Reach for `sine`, `wiggle`, `audio` or `table` nodes first.

## Batch

Several independent edits (setting three exposed values, binding three properties) go in one `batch` call where the harness offers it, or in one `recipe_build` when they belong to one new graph.

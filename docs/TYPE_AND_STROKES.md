# Vertical text and stroke styles

## Vertical text

Paragraph panel > Vertical (or `layer.setText {direction: vertical}`) sets a text layer in columns. Each line becomes a column, the first on the right and the next ones to its left. Characters run top to bottom:

- Chinese, Japanese and Korean characters, kana, full-width forms, circled numbers, symbols and emoji stand upright, each taking one em.
- Latin letters, digits and other characters turn sideways (rotated 90 degrees), as they do in vertical Japanese and Chinese typesetting.

This follows the upright ranges of the Unicode vertical orientation property (UAX #50) for those scripts; it is not the full per-character table, so a few punctuation marks keep the sideways orientation where a typesetter would stand them upright. Vertical text is point text: a paragraph box does not wrap it. Horizontal turns it back; character styles, animators and the text itself are kept either way.

## Gradients along and across a stroke

A Gradient Stroke's Type now has two more choices:

| Type | Colour changes |
| --- | --- |
| Along Stroke | from the start of the path to its end, following every curve |
| Across Stroke | from one edge of the stroke to the other |

The gradient's colours and opacity stops are the same as for Linear and Radial. Along and Across use the stroke width and the width profile below; dashes, line caps and the taper lengths apply to Linear and Radial only.

## Variable width

Every stroke's Taper group has a Width Profile: points along the path, each a position and a width in percent, for example `0:10, 0.5:100, 1:10` (thin, full width in the middle, thin). Positions are 0 to 1 (or 0 % to 100 %); widths are a percentage of Stroke Width. Between points the width eases smoothly. An empty profile leaves the stroke as it was. It works with the start and end tapers and with Wave.

## Mesh gradient fill

Shape layers have a new item, Add > Mesh Gradient Fill: a 3 x 3 grid of colours (Top Left to Bottom Right) blended smoothly over the shape's bounds, so corners and edges can each have their own colour. It fills like a Fill and has its own Opacity; every colour can be keyframed.

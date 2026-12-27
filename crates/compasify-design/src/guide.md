# Making designs

A design is one or more pages of a fixed size with elements placed on them. You change it with a list of operations that apply together or not at all. Work in this order:

1. `design_brand` once per organization. Use its colors, fonts, logos and guidance unless the person asks for something else.
2. Decide the message, the paper size, two fonts, three to five colors and a grid before you place anything.
3. `design_create` with every element of the first page in `ops`. Build further pages with `design_edit`, one or two pages per call. A design needs no project: pass `project_key` only when it belongs to one, and `issue_key` when it is made for an issue. `design_list` finds what already exists.
4. `design_preview` and look at the picture. Then fix the `problems` in the answer and everything you see yourself: crowding, uneven gaps, weak contrast, a photo cropped badly, text over a busy photo.
5. Preview again. Stop when nothing would make a designer wince.

## Sizes

All positions and sizes are pixels at 96 per inch, measured from the top left corner of the page. `unit` changes how sizes are shown to people; only `width` and `height` of `design_create` are read in it.

A3 1123×1587 · A4 794×1123 · A5 559×794 · A6 397×559 · Letter 816×1056 · Legal 816×1344 (swap for landscape) · poster 18×24 in 1728×2304 · business card 336×192 · slides 1920×1080 · Instagram post 1080×1350 or 1080×1080 · story 1080×1920 · Facebook cover 1640×624 · YouTube thumbnail 1280×720 · logo 500×500. 1 mm = 3.78 px.

Type sizes that work on A4: title 48–90, heading 24–34, body 14–17, small print 10–12. On a 1920×1080 slide: title 80–130, heading 44–60, body 28–36. On 1080×1350: title 90–150, body 32–42. Scale others alike.

## Operations

- `{"op":"add","page":1,"elements":[…]}` puts elements on top, in order from back to front. `index` puts them further back; 0 is the very back.
- `{"op":"update","ids":["title"],"set":{"color":"#111827","size":60}}` replaces those fields. `null` clears one. Nested values such as `shadow` are replaced whole.
- `{"op":"remove","ids":[…]}`
- `{"op":"order","ids":[…],"to":"front|back|forward|backward"}`
- `{"op":"align","ids":[…],"to":"left|center|right|top|middle|bottom","page":true}` lines up with the page, or with each other without `page`.
- `{"op":"distribute","ids":[…],"axis":"horizontal|vertical","gap":24}` spreads evenly, or with that gap.
- `{"op":"add_page","page":{"id":"p2","name":"Agenda","background":"#0f172a","elements":[…]},"index":1}`
- `{"op":"update_page","page":1,"set":{"background":"#fff7ed","name":"Cover","notes":"…"}}`, `{"op":"remove_page","page":3}`, `{"op":"arrange_pages","ids":[…]}`
- `{"op":"copy_page","page":1,"rows":[{"name":"An"},{"name":"Bình"}]}` makes one copy per row, with `{{name}}` in texts, links and codes replaced. An image element named `{{photo}}` takes `"photo":"asset:ID"`. Without `rows` it makes one plain copy.
- `{"op":"update_design","set":{"palette":["#…"],"bleed":11.34}}`. Bleed is for print; 11.34 px is 3 mm.
- `{"op":"recolor","colors":{"#ea580c":"#2563eb"}}` swaps colors everywhere, or on one `page`.
- `{"op":"resize","width":1080,"height":1350}` moves the whole design to another size and rearranges it. Look at the result and repair it.

`page` is a number counting from 1 or a page id. Give elements short ids of your own (`title`, `card1-icon`): you need them to change things later.

## Elements

Every element has `type`, `x`, `y`, `w`, `h` and may have `id`, `name`, `rotation` (degrees), `opacity` (0–1), `shadow` `{"x":0,"y":8,"blur":24,"color":"#00000033"}`, `blend` (multiply, screen, overlay, darken, lighten, soft-light, hard-light, difference, luminosity, color), `group` (elements with the same group move together), `link`, `locked`, `flip_x`, `flip_y`.

Colors are `#rrggbb`, or `#rrggbbaa` with transparency. `fill` and `background` also take `{"gradient":"linear","angle":90,"stops":[{"color":"#000000cc","at":0},{"color":"#00000000","at":1}]}` (0 runs left to right, 90 top to bottom; or `radial`) and `{"image":"asset:ID"}`.

**text** — `text`, or `runs` for mixed looks: `[{"text":"Sale "},{"text":"50%","weight":700,"color":"#dc2626"}]`. With `font`, `size`, `weight`, `italic`, `underline`, `strike`, `uppercase`, `color`, `align` (left, center, right, justify), `line_height` (1.35; use 1.05–1.15 for titles), `letter_spacing` (part of the size: 0.08 suits small capitals), `list` (bullet, number, check; one item per line). Give `w` and leave out `h`: the height is measured and comes back in `boxes`. Without `w` the box hugs one line. `fill` paints the letters with a gradient. `effect` `{"type":"shadow|lift|hollow|splice|outline|echo|glitch|neon|background","color":"#…","amount":50,"direction":45}`. `curve` from -100 to 100 bends one line.

**shape** — `shape` with `fill`, `stroke` `{"color","width","dash":"solid|dashed|dotted"}` and `radius` for rounded corners. A shape can hold `text` with all text fields and `valign` (top, middle, bottom); it is centered unless you say otherwise. Use this for buttons, badges and numbered dots. For a card with an icon, draw an empty shape and put the icon and separate texts on it. Shapes: rect, pill, ellipse, ring, and the ones `design_guide` lists.

**line** — `from` [x,y] and `to` [x,y], `stroke`, `start` and `end` (none, arrow, triangle, circle, square, diamond, bar), `route` (straight, elbow, curve).

**image** — a photo in a box. Name it one of these ways: `"photo":"coffee beans on wood"` searches free photos in English (two or three plain words) and takes the best match, `"url":"https://…"` fetches one, `"src":"asset:ID"` uses one that is already on the page. It fills its box and is cut to fit; `crop` `{"x":0.5,"y":0.3,"zoom":1.2}` chooses the part that shows and `"fit":"contain"` shows all of it. `shape` cuts it to any shape, `radius` rounds it. `filter` `{"brightness","contrast","saturation","warmth","tint","fade","blur","vignette","sepia"}` from -100 to 100, or `{"duotone":["#1e1b4b","#fde68a"]}`.

**svg** — `"icon":"coffee"` for a line icon, `"solid/coffee"` or `"duotone/coffee"` for the other styles, tinted by `color`. Or `svg` with your own drawing, for illustrations, patterns and logos; draw with a `viewBox` and no scripts, styles sheets or outside links. `colors` swaps colors in it.

**path** — `d` (SVG path data) in a `view` [width, height], with `fill` and `stroke`.

**table** — `rows`: lists of cells, each a text or `{"text","fill","color","weight","align"}`. With `columns` (relative widths), `header`, `header_fill`, `header_color`, `stripe`, `stroke`, `size`, `padding`. The height is measured.

**chart** — `chart` (column, bar, stacked_column, stacked_bar, line, area, pie, donut, radar, progress_bar, progress_ring), `labels`, `series` `[{"name":"2026","values":[3,5]}]`, `palette`, `legend`, `values`, `size`.

**qr** — `value`, `color`, `fill`.

## Fonts

All of them write Vietnamese. Use only these and the brand's own: Inter, Be Vietnam Pro, Montserrat, Roboto, Open Sans, Nunito, Quicksand, Raleway, Lexend, Space Grotesk, Josefin Sans (sans) · Oswald, Barlow Condensed, Anton, Alfa Slab One, Bungee (strong titles) · Playfair Display, Lora, EB Garamond, Cormorant Garamond (serif) · Lobster, Pacifico, Dancing Script, Patrick Hand (script, for a word or two) · JetBrains Mono.

Pairs that work: Playfair Display + Inter, Anton + Be Vietnam Pro, Montserrat 900 + Open Sans, Cormorant Garamond + Josefin Sans, Space Grotesk + Inter, Lexend + Lora.

## What makes it look designed

- One thing dominates each page. The title is at least three times the body size, and there are no more than three levels.
- Keep margins of 6–8% of the short side and the same few gaps everywhere (for example 12, 24, 48). Line things up on shared edges, and leave space empty on purpose.
- Choose a layout with character: a photo to the edge on one half, an oversized number, a colored band, overlapping shapes, a cut-out photo. Do not center everything and do not repeat the same card grid on every page.
- Take a background, a dark, a strong accent and one or two supporting tones. Use the accent for a tenth of the page. Avoid purple-to-blue gradients unless they are the brand's.
- Text over a photo needs help: a gradient from `#000000cc` to `#00000000`, a solid panel, or a calm part of the photo.
- Body text contrast is 4.5 or more. Left-align anything longer than two lines, with 45–75 characters per line.
- Icons in one design share one style, size and color. A photo says more than three icons. After `photo`, look at the preview: the best match by words can still be the wrong picture for the message.
- Write real, specific wording in the person's language. Never leave placeholders, and never invent facts such as dates, prices, phone numbers or quotes: ask, or leave the item out and say so.
- For print, let backgrounds run to all edges, set the bleed, and keep text 5 mm inside.
- Pages of one design share margins, fonts and a recurring detail, but vary in layout.

## Example

A4 poster, one call:

```json
[
 {"op":"update_page","page":1,"set":{"name":"Poster","background":"#fbf3e4"}},
 {"op":"add","page":1,"elements":[
  {"id":"photo","type":"image","photo":"coffee beans close up","x":0,"y":0,"w":794,"h":620},
  {"id":"shade","type":"shape","shape":"rect","x":0,"y":260,"w":794,"h":360,"fill":{"gradient":"linear","angle":90,"stops":[{"color":"#1c0f0a00","at":0},{"color":"#1c0f0af2","at":1}]}},
  {"id":"kicker","type":"text","text":"Buôn Ma Thuột · 10–12.3","x":56,"y":392,"w":680,"size":17,"weight":700,"uppercase":true,"letter_spacing":0.14,"color":"#f6b73c"},
  {"id":"title","type":"text","text":"Lễ hội\ncà phê","x":52,"y":424,"w":690,"font":"Playfair Display","size":84,"weight":900,"line_height":1.02,"color":"#fffaf0"},
  {"id":"lead","type":"text","text":"Ba ngày gặp người trồng, thử hạt mới rang và học pha một tách thật ngon.","x":56,"y":668,"w":430,"size":21,"color":"#3b2418"},
  {"id":"rule","type":"line","from":[56,800],"to":[738,800],"stroke":{"color":"#3b241833","width":1}},
  {"id":"i1","type":"svg","icon":"duotone/coffee","x":56,"y":830,"w":44,"h":44,"color":"#a4431c"},
  {"id":"t1","type":"text","runs":[{"text":"Thử hạt mới\n","weight":700},{"text":"40 gian hàng rang xay"}],"x":114,"y":828,"w":200,"size":15,"color":"#3b2418"},
  {"id":"qr","type":"qr","value":"https://example.com/ve","x":618,"y":840,"w":120,"color":"#3b2418"},
  {"id":"cta","type":"shape","shape":"pill","text":"Đặt vé miễn phí","x":56,"y":1000,"w":240,"h":56,"fill":"#a4431c","color":"#ffffff","size":18,"weight":700}
 ]}
]
```

# draw.io viewer

- `viewer-static.min.js`, `stencils.min.js` and `img/` are unmodified copies from
  https://github.com/jgraph/drawio, tag `v33.0.9` (`src/main/webapp/js/` and `src/main/webapp/img/`).
- The code is under the Apache License 2.0 in `LICENSE`. The icons and stencils are under the terms in
  `img/LICENSE`: they may not be used in Atlassian products or anything sold through their marketplace.
- The page loads `stencils.min.js` and the images only when a diagram uses them.
- `frame.js` is ours. It runs with the viewer in a sandboxed iframe built by
  `resources/js/components/docs/DrawioDiagram.tsx`, whose policy blocks every outside request, so diagrams
  never leave the server.

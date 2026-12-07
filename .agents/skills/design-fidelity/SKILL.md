---
name: design-fidelity
description: Use when implementing or changing UI based on supplied design references, especially docs/reference/ui-design.html.
---

# Design fidelity

When implementing a design based on `docs/reference/ui-design.html`:

1. Treat the reference HTML/CSS and supplied screenshots as the specification. Inspect them and the existing templates/styles before editing.
2. The reference HTML stores its design pages in a compressed `__bundler/manifest` that is unpacked by the browser at runtime. Inspect the unpacked page/template data (or the rendered page) to find its SVGs; the outer HTML source does not contain the SVG markup literally.
3. Take SVG assets directly from that unpacked design data by copying their markup. Do not redraw, approximate, or replace them with newly created or externally sourced SVGs.
4. Preserve the reference's layout, spacing, typography, colors, and responsive behavior. Reuse existing CSS tokens and components only when doing so does not reduce fidelity.
5. If the reference is ambiguous or conflicts with existing patterns, ask before inventing a visual decision.
6. For user-visible changes, inspect the rendered page in Chromium at the reference viewport. Capture and open screenshots of the exact changed state, compare them with the reference, and fix the largest differences before reporting the work complete.
7. Do not claim visual verification unless the rendered screenshot was actually opened and inspected.

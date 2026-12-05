# CodeBlock

A dark code box with an optional header row for the file name, used for every code sample and every piece of compiler output.

- Background `code-bg`, text `code-text`, `radius-lg`, 16px by 18px padding, the `code` text style.
- The header row uses `code-head`, with a hairline below it.
- A failing example adds a red-tinted border, the `Does not compile` badge (`fails-text` on `fails-bg`, pill radius) and, just before the badge, the puzzled Ori icon at 30px (`assets/Mascot/ori-confused.svg`).
- Wide code scrolls inside the box; the page never scrolls sideways.

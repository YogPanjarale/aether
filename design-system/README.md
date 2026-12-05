# Aether

The design system of the Aether language guide: a calm technical manual with one small mascot. It is built from the guide's own theme (`docs/theme/style.css`) and mascot source (`docs/art/mascots.js`), so these values are the ones the site uses.

## Principles

- **The guide is about the language.** Typography, code and diagrams carry the page; colour and art stay in the margins.
- **Honest by default.** Aether is a design draft. Status is always visible (the `Design draft` chip, `planned` callouts), and examples are marked illustrative.
- **Code is dark in both themes.** Code blocks and compiler output always sit on `code-bg`, so syntax colours never change.
- **Borders, not shadows.** Surfaces are separated by `rule` hairlines and `bg-soft` fills. `shadow-pop` is only for things that float.
- **One accent at a time.** Amber is the brand; blue is for links and interaction. Neither is used for long text.

## Voice

Plain, direct and specific, in British spelling (organised, behaviour). Sentences say what the compiler does and what the reader types. No hype, no exclamation marks, no claims of guaranteed safety or real-time behaviour. Numbers that are estimates say so, and sample output says it is illustrative.

Headings are sentence case and state the topic (`Moves and copies`, not `Understanding Moves!`). Labels such as `Does not compile` are short and literal.

## Colour

- Page: `bg`, with `bg-soft` for the sidebar, cards and inputs, and `rule` for every hairline.
- Text: `text` for prose, `muted` for anything secondary. Both pass 4.5:1 on `bg` and `bg-soft` in both themes.
- Interaction: `link` for links, the active page and focus; `nav-active` behind the current or hovered item.
- Brand: `brand-navy` and `brand-amber` come from the logo. Use them for large marks and fields, not text.
- Callouts: each kind pairs a title colour with its background (`note`/`note-bg`, `tip`/`tip-bg`, `warning`/`warning-bg`, `design`/`design-bg`, `planned`/`planned-bg`). Body text inside a callout stays `text`.
- Code: `code-bg` and `code-text`, with the `syn-*` colours for highlighting and `diag-*` for compiler output.

Known weak pairs: `accent` on `bg` is 3.3:1 in the light theme, and `planned` on `planned-bg` about 4.2:1; both are used only for bold labels of 12px and up.

## Type

Three system stacks and no web fonts, so pages render instantly offline:

- `serif` (Iowan Old Style, Palatino) for page titles, section titles, card titles and the wordmark.
- `sans` (the system UI face) for prose, h3 and interface text.
- `mono` for code, file names and compiler output, with ligatures off.

Body text is 16px with a 1.7 line height in a column no wider than 780px. Nothing is smaller than 13px except the capitalised `label` style.

## Layout

Three columns on wide screens: a 290px sidebar on `bg-soft`, the article (max 780px), and a 230px "On this page" list. The table of contents drops below 1200px; the sidebar becomes a slide-over below 900px, with a 16px gutter. Tables and code blocks scroll sideways inside their own box, never the page.

## Components

- **Code block:** dark box, `radius-lg`, optional file name in a header row. A failing example adds a red-tinted border, the `Does not compile` badge and the puzzled Ori icon. See `components/CodeBlock`.
- **Callout:** a tinted box with a capitalised title: Note, Tip, Warning, Design note, Planned. See `components/Callout`.
- **Card:** a linked box on `bg-soft` with a serif title and a muted line. See `components/Card`.

## Iconography

There is no icon set. The interface uses two text glyphs (☰ for the menu, ◐ for the theme switch) and the logo. Meaning is always carried by words, not icons alone.

## Logo

The mark is a navy disc with an amber planet and a tilted grey orbit carrying one small moon (`assets/Logo/aether-mark.svg`). It sits at 26px beside the serif wordmark "Aether" in the top bar, and is the favicon. Don't recolour it or put it on busy backgrounds.

## Mascot: Ori

Ori is a small satellite with a dark visor and two amber pixel eyes, drawn flat with one navy line and one shadow tone (`ori-*` colours). Ori is deliberately abstract: no mouth, no limbs, no human features. Six drawings are in `assets/Mascot`.

Ori appears only where a picture says something faster than words:

| Place | Size | Drawing |
| --- | --- | --- |
| Beside a code example that does not compile | 30px | `ori-confused.svg` |
| The introduction, floated beside the first paragraph | 120px (80px on phones) | `ori-wave.svg` |
| End of the first tutorial | 72px | `ori-joy.svg` |
| Empty search results, the 404 page | 60px, 160px | `ori-sleepy.svg` |
| Footer, peeking over the rule | 60px, cropped | `ori-happy.svg` |

Never put Ori inside compiler output, diagnostics, tables or diagrams, never more than once per screen except the footer, and hide Ori when printing. Images are decorative: `alt=""`, with a `title` where the meaning helps.

## Accessibility

- Text pairs: `text` and `muted` on `bg`, `bg-soft` and every callout background pass 4.5:1 in both themes.
- Focus: a 2px `link` outline on inputs and links.
- Colour is never the only signal: failing code also says `Does not compile`, callouts have a written title.

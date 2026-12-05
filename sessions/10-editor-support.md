# Sitting 10: editor support (VS Code)

Added by the owner after sitting 4. It covers syntax colours and the file icon. Inline errors come in sitting 12, once the parser exists.

**Goal:** opening an `.ae` file in VS Code looks like a real language. Keywords, types, quantity literals with their units, attributes, strings, comments and diagnostics-code references each get their own colour, and the file shows Ori's visor as its icon. Markdown files with `aether` code blocks are coloured too. The guide's website uses the same grammar, so the editor and the site match.

**Done when:**

- **`editors/vscode/` is a VS Code extension**, with no runtime code: only a manifest, a grammar, a language configuration and icons.
  - `package.json` contributes the `aether` language (`.ae`, aliases `Aether`), with `icon` set to the visor icon in light and dark versions.
  - `syntaxes/aether.tmLanguage.json` holds the TextMate grammar, built from `SPEC.md` section 2 and the token kinds in `aether_syntax`. The scopes:
    - all 75 reserved keywords, split into `keyword.control` (if, match, for, …), `keyword.other.declaration` (fn, struct, system, task, …) and `keyword.operator.word` (and, or, not, as);
    - contextual task-header words (`every deadline priority min_interval on owns state`) highlighted only in a task-header position;
    - `@attribute` names;
    - `constant.numeric` for numbers, plus `keyword.other.unit` on the unit of a quantity literal, so `100` and `ms` can be coloured separately;
    - strings with `constant.character.escape` and `{interpolation}`;
    - characters, `///` doc comments, `//` comments;
    - type names (capitalised identifiers), `entity.name.function` at definitions and calls, and `.Variant` shorthand.
  - `syntaxes/aether-markdown.tmLanguage.json` is an injection grammar that colours fenced blocks tagged `aether`, including the guide's `aether src/main.ae fails` form.
  - `language-configuration.json` sets `//` comments, brackets, auto-closing pairs and indentation after `{`.
  - `icons/ae-file.svg`: Ori's visor (navy pill, two amber pixel eyes) drawn for 16 px, with a dark-theme variant. It's derived from `docs/art/mascots.js`.
  - A `README.md`, and a script that packages the extension as a `.vsix` with `vsce`.
- **Grammar tests:** `vscode-tmgrammar-test` snapshot tests over the demo program and one file per token kind, run with `npm test` in `editors/vscode/`. A Rust test checks that the grammar's keyword list equals `Keyword::ALL`, so the two can't drift apart.
- **The website** highlights `aether` blocks with Shiki, loading the same `aether.tmLanguage.json`. The colours map onto the existing `syn-*` design tokens, so the site looks the same, and the hand-written regex highlighter for Aether in `docs/theme/highlight.js` is removed. The `diag`, `sh`, `toml` and `text` highlighters stay.
- **Owner check-in:** install the `.vsix`, look at `examples/obc/src/main.ae` and `SPEC.md`, and adjust the colours if needed.

**Note:** VS Code shows a language's own icon only when the active file-icon theme doesn't define one for that file type. The default Seti theme does use it. If a theme overrides it, the README says how to switch.

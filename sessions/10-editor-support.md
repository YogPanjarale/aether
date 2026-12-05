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

## Done

**Built (`editors/vscode/`):**

- **`syntaxes/aether.tmLanguage.json`:**
  - All 75 reserved keywords, in five groups: `keyword.control`, `keyword.other.declaration`, `keyword.operator.word`, `constant.language.boolean` for `true`/`false`, and `variable.language.self` for `self`/`Self`.
  - Quantity literals, with `constant.numeric` on the number and `keyword.other.unit` on the unit, using the lexer's unit table, longest first.
  - Hex, binary and float numbers.
  - Strings with escapes, invalid escapes, `{{`/`}}` and `{path:?}` interpolation; characters; `///` and `//` comments.
  - Attributes. Type names, `ALL_CAPS` constants, `.Variant` shorthand, and functions at definitions, calls and task names.
  - Contextual words only in their positions: task and interrupt headers (`every deadline priority min_interval on fault restart ignore background`), devices (access modes), packets (`per`), and `range` after a type name. `let every = 1` stays plain.
  - For the guide, which covers more than M1: tagged literals (`hex"…"`), `#macros`, and later-milestone words (`rpc`, `params`, `stream T`, `par for`, `quote {`, …), only where they start a declaration.
- **`syntaxes/aether-markdown.tmLanguage.json`:** an injection that colours ` ```aether ` and ` ```ae ` blocks in Markdown, including the guide's ` ```aether src/main.ae fails ` form.
- **Everything else:**
  - `language-configuration.json`: `//` comments, brackets, auto-closing pairs, indentation, and `///` continued on Enter.
  - `icons/ae-file-light.svg` and `ae-file-dark.svg`: Ori's visor at 16 px, in the colours from `docs/art/mascots.js`. The dark variant has a cream outline so the navy pill shows on dark backgrounds.
  - `package.json`, `README.md`, `.vscodeignore`. `npm run package` writes `aether.vsix` (7.5 KB).

**Tests:**

- **`npm test`:** about 100 scope assertions in three files (literals, keywords and names, items), generated from readable cases in `tests/gen.py`.
- **`cargo test`:** `editor_grammar.rs` checks that the grammar's keywords equal `Keyword::ALL`, that its units equal `UNITS`, and that no unit comes after its own prefix.

**The website** now highlights `aether` blocks with this grammar through `vscode-textmate` and `vscode-oniguruma` (pinned in `docs/package.json`). Scopes map to the site's existing classes, so the CSS is unchanged. The hand-written Aether regex highlighter is gone; `diag`, `sh` and `toml` are unchanged.

- **Compared against the old build:** the text of all 238 blocks is identical. The only colour changes:
  - task names are now coloured as functions;
  - `on fault restart` and `background` in task headers are keywords;
  - words such as `rpc`, `stream` and `slot` are no longer keywords when they're used as names (`rpc.Status`, `let stream = …`).
- **Fixed from the comparison:** `const fn` named a constant `fn`; `interrupt` headers weren't coloured.

**Different from the brief:**

- `vscode-textmate` instead of Shiki for the site. It's the tokenizer Shiki is built on, and it lets scopes map to the site's existing CSS classes instead of Shiki's inline styles.
- No snapshot test over the demo. It would need a copy of the demo inside `editors/vscode`, which would drift. The assertion tests cover each token kind, and the site build exercises the grammar on all 238 guide blocks.

**Not tested automatically:** the Markdown injection (it needs VS Code's Markdown grammar), and how the icon looks in VS Code. Both are part of the owner check-in.

**Owner check-in (pending):** install `aether.vsix`, open `examples/obc/src/main.ae` and `SPEC.md`, and say which colours to change. VS Code's theme decides the actual colours for each scope. The site's colours come from `docs/theme/style.css`.

**Time:** one sitting.

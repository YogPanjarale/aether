# Sitting 68: `.d.ts`, an example, tests and docs

**Done when:** `aether build` writes TypeScript types, an example shows both directions, tests run it in Node, and the docs describe what's built.

## Done

- **`<name>.d.ts`:** `start`, its options, and each export with TypeScript types. Typed arrays also accept `ArrayLike`, since the wrapper copies.
- **Example:** `examples/web/gauge`. A task draws a simulated temperature through `src/gauge.js`; the page calls `fahrenheit` and `mean`, and `mean` of nothing throws `AetherFault: ArithmeticFault`. Its release build is 42 KB.
- **Tests:**
  - `javascript_and_aether_call_each_other` runs the gauge in Node.
  - `a_web_module_without_systems_is_called_from_javascript` runs `tests/ui/js/called.ae`, covering strings both ways, `bigint`, a call back into an export, `js` log lines and a user fault by name.
  - `tests/ui/js/` has eight UI tests.
- **Explain:** `E1201`, `E1202`.
- **SPEC:** new D.5, "JavaScript functions"; D.2 and D.3 point to it; section 14 has `E1201` and `E1202`.
- **Elsewhere:** the guide's diagnostics index (`E1202`), PLAN's check-in for 65–68, and the CLAUDE.md layout.

**Totals:** 357 compiler tests and 8 runtime tests pass. Clippy is clean on the host, rp2040 and the browser. fmt is clean.

**Left for later:**
- `@derive(Js)` structs, `JsValue`, `String<N>`, and `Str` returned from JavaScript.
- `Result` turned into a thrown error; `async fn` as `Promise`.
- The effects report listing what `extern "js"` functions are assumed to do.
- **Not tried:** a real browser. The pages use only standard APIs, but nobody has opened them.

**Next:** the minimal DOM layer (69–70).

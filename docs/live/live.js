// Starts a live demo: imports the compiled program's loader beside the
// page, and says plainly why when it can't.
window.liveDemo = async function (name, run) {
  const fail = (text) => {
    const p = document.createElement("p");
    p.className = "live-error";
    p.textContent = text;
    document.body.prepend(p);
  };
  if (location.protocol === "file:") {
    fail("Live demos need the guide served over HTTP, because browsers don't load WebAssembly modules from files. In docs/, run `npx serve book` or `python3 -m http.server -d book`, and open the page from there.");
    return;
  }
  // Relative to the page: a script's own `import()` would resolve against
  // this file's address instead.
  const loader = new URL(`./${name}.js`, location.href).href;
  if (!(await fetch(loader, { method: "HEAD" })).ok) {
    fail("This demo isn't built: the guide was built without the Aether compiler. Build the compiler, then run `npm run build` in docs/ again (set AETHER to the compiler's path if it isn't found).");
    return;
  }
  try {
    await run(await import(loader));
  } catch (e) {
    fail(`The demo stopped: ${e.name}: ${e.message}`);
  }
};

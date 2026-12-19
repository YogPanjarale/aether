// The linker built into `aether` (DISTRIBUTION.md, D2): LLVM's lld for
// ELF (Linux, the RP2040), COFF (Windows, through its MinGW driver) and
// WebAssembly, called in the
// compiler's own process, so no outside linker is needed. Compiled only
// with the `bundled-lld` feature (build.rs).

#include "lld/Common/Driver.h"
#include "llvm/Support/raw_ostream.h"

#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

LLD_HAS_DRIVER(elf)
LLD_HAS_DRIVER(coff)
LLD_HAS_DRIVER(wasm)
LLD_HAS_DRIVER(mingw)

// Runs lld with `argv`, whose first entry (`ld.lld`, `lld-link` or
// `wasm-ld`) picks the kind. Its messages go to `*messages`, which the
// caller frees with `aether_lld_free`. Returns lld's exit code.
extern "C" int aether_lld(int argc, const char **argv, char **messages) {
    std::vector<const char *> args(argv, argv + argc);
    std::string text;
    llvm::raw_string_ostream os(text);
    lld::Result r = lld::lldMain(args, os, os,
                                 {{lld::Gnu, &lld::elf::link},
                                  {lld::MinGW, &lld::mingw::link},
                                  {lld::WinLink, &lld::coff::link},
                                  {lld::Wasm, &lld::wasm::link}});
    os.flush();
    *messages = strdup(text.c_str());
    return r.retCode;
}

extern "C" void aether_lld_free(char *p) { free(p); }

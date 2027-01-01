"""Writes the *.test.ae grammar tests from readable cases.

Each case is a source line and a list of (text, scope) checks: the first
occurrence of `text` in the line (or the n-th, written `text#n`) must have
`scope`. A scope starting with `- ` must be absent. Run: python3 tests/gen.py
"""
import pathlib

def write(name, title, cases):
    out = [f'// SYNTAX TEST "source.aether" "{title}"', ""]
    for line, checks in cases:
        out.append(line)
        for text, scope in checks:
            nth = 1
            if "#" in text and text.rsplit("#", 1)[1].isdigit():
                text, nth = text.rsplit("#", 1)
                nth = int(nth)
            col = -1
            for _ in range(nth):
                col = line.index(text, col + 1)
            if col < 2:
                # Columns under the `//` use `<`, then `~` to skip, then `-` per character.
                out.append("// <" + "~" * col + "-" * len(text) + " " + scope)
            else:
                out.append("//" + " " * (col - 2) + "^" * len(text) + " " + scope)
    pathlib.Path(__file__).with_name(name).write_text("\n".join(out) + "\n")

write("literals.test.ae", "numbers, quantities, strings and characters", [
    ("let a = 42", [("42", "constant.numeric.aether")]),
    ("let b = 0x4001_2000", [("0x4001_2000", "constant.numeric.hex.aether")]),
    ("let c = 0b1010", [("0b1010", "constant.numeric.binary.aether")]),
    ("let d = 1.0e-3", [("1.0e-3", "constant.numeric.aether")]),
    ("let e = 100 ms", [("100", "constant.numeric.aether"), ("ms", "keyword.other.unit.aether")]),
    ("let f = 3.7V", [("3.7", "constant.numeric.aether"), ("V", "keyword.other.unit.aether")]),
    ("let g = 7.66 km/s", [("km/s", "keyword.other.unit.aether")]),
    ("let h = 21.5 degC", [("degC", "keyword.other.unit.aether")]),
    ("let i = 5 kgf", [("5", "constant.numeric.aether"), ("kgf", "- keyword.other.unit.aether")]),
    ("let m = 500 kg", [("kg", "keyword.other.unit.aether")]),
    ("let n = 66000 N*s", [("N*s", "keyword.other.unit.aether")]),
    ("let o = 9.81 m/s^2", [("m/s^2", "keyword.other.unit.aether")]),
    ("let j = 16 KiB", [("KiB", "keyword.other.unit.aether")]),
    ("let r = 0..19", [("0", "constant.numeric.aether"), ("..", "keyword.operator.aether"), ("19", "constant.numeric.aether")]),
    ('let s = "a\\n\\u{1F600}b"', [('"', "punctuation.definition.string.begin.aether"), ("\\n", "constant.character.escape.aether"),
                                    ("\\u{1F600}", "constant.character.escape.aether")]),
    ('let t = "bad \\q"', [("\\q", "invalid.illegal.escape.aether")]),
    ('log.info("got {n} frames, {e:?}, {{literal}}")', [("{n}", "meta.interpolation.aether"), ("n", "- meta.interpolation.aether"),
        (":?", "storage.modifier.format.aether"), ("{{", "constant.character.escape.brace.aether")]),
    ("let u = 'A'", [("'A'", "string.quoted.single.aether")]),
    ('let k = hex"00ff"', [("hex", "storage.type.string.tag.aether"), ('"00ff"', "string.quoted.double.aether")]),
    ("#emit(x)", [("#emit", "entity.name.function.macro.aether")]),
    ("let v = '\\n'", [("'\\n'", "string.quoted.single.aether")]),
])

write("keywords.test.ae", "keywords, operators and names", [
    ("/// Doc comment.", [("/// Doc comment.", "comment.line.documentation.aether")]),
    ("//// Four slashes are an ordinary comment.", [("////", "comment.line.double-slash.aether")]),
    ("pub fn read(adc: &var Adc) -> Result<Reading, AdcError> uses hw {", [
        ("pub", "keyword.other.declaration.aether"), ("fn", "keyword.other.declaration.aether"),
        ("read", "entity.name.function.aether"), ("var", "keyword.other.declaration.aether"),
        ("Adc", "entity.name.type.aether"), ("->", "keyword.operator.aether"), ("Result", "entity.name.type.aether"),
        ("uses", "keyword.other.declaration.aether")]),
    ("    if a and not b or c { return } else { raise F.X }", [
        ("if", "keyword.control.aether"), ("and", "keyword.operator.word.aether"), ("not", "keyword.operator.word.aether"),
        ("or", "keyword.operator.word.aether"), ("return", "keyword.control.aether"), ("else", "keyword.control.aether"),
        ("raise", "keyword.control.aether")]),
    ("    while busy bound 64 { loop { break } }", [("while", "keyword.control.aether"), ("bound", "keyword.control.aether"),
        ("loop", "keyword.control.aether"), ("break", "keyword.control.aether")]),
    ("    let ok = true", [("let", "keyword.other.declaration.aether"), ("true", "constant.language.boolean.aether")]),
    ("    self.count = Self.empty()", [("self", "variable.language.self.aether"), ("Self", "variable.language.self.aether"),
        ("empty", "entity.name.function.call.aether")]),
    ("    let m = Some(x) as UInt8", [("Some", "support.constant.variant.aether"), ("as", "keyword.operator.word.aether"),
        ("UInt8", "entity.name.type.aether")]),
    ("    let s = .Nominal", [(".", "punctuation.accessor.aether"), ("Nominal", "variable.other.enummember.aether")]),
    ("    let q = Mode.Safe", [("Mode", "entity.name.type.aether"), ("Safe", "entity.name.type.aether"),
        ("Safe", "- variable.other.enummember.aether")]),
    ("    x += BATTERY_CH", [("+=", "keyword.operator.aether"), ("BATTERY_CH", "variable.other.constant.aether")]),
    ("@derive(Copy, Eq)", [("@", "punctuation.definition.attribute.aether"), ("derive", "entity.other.attribute-name.aether")]),
    ("const LIMIT: UInt8 range 0..19 = 5", [("const", "keyword.other.declaration.aether"), ("LIMIT", "variable.other.constant.aether"),
        ("UInt8", "entity.name.type.aether"), ("range", "keyword.other.range.aether")]),
    ("let range = 1", [("range", "- keyword.other.range.aether")]),
    ("const fn crc(x: UInt8) -> UInt16 { }", [("const", "keyword.other.declaration.aether"), ("fn", "keyword.other.declaration.aether"),
        ("fn", "- variable.other.constant.aether"), ("crc", "entity.name.function.aether")]),
    ("    rpc list(Query) -> List", [("rpc", "keyword.other.declaration.later.aether")]),
    ("let rpc = 1", [("rpc", "- keyword.other.declaration.later.aether")]),
    ("    rpc watch(F) -> stream Housekeeping", [("stream", "keyword.other.declaration.later.aether")]),
    ("let stream = accept()", [("stream", "- keyword.other.declaration.later.aether")]),
    ("struct Reading { }", [("struct", "keyword.other.declaration.aether"), ("Reading", "entity.name.type.aether")]),
    ("match m { _ => 0 }", [("match", "keyword.control.aether"), ("=>", "keyword.operator.aether")]),
])

write("items.test.ae", "systems, tasks, devices and packets", [
    ("system Obc {", [("system", "keyword.other.declaration.aether"), ("Obc", "entity.name.type.aether")]),
    ("    task sample every 100 ms deadline 20 ms priority 3", [
        ("task", "keyword.other.declaration.aether"), ("sample", "entity.name.function.task.aether"),
        ("every", "keyword.other.task.aether"), ("deadline", "keyword.other.task.aether"), ("priority", "keyword.other.task.aether"),
        ("ms", "keyword.other.unit.aether")]),
    ("        owns adc = board.adc1", [("owns", "keyword.other.declaration.aether"), ("board", "keyword.other.declaration.aether")]),
    ("        on fault restart", [("on", "keyword.other.task.aether"), ("fault", "keyword.other.task.aether"),
        ("restart", "keyword.other.task.aether")]),
    ("    {", []),
    ("        let every = 1", [("every", "- keyword.other.task.aether")]),
    ("    }", []),
    ("    task h on to_health.rx min_interval 100 ms", [("on", "keyword.other.task.aether"), ("min_interval", "keyword.other.task.aether")]),
    ("    { }", []),
    ("    interrupt uart_rx on board.uart1.rx priority 5 { }", [("interrupt", "keyword.other.declaration.aether"),
        ("priority", "keyword.other.task.aether")]),
    ("}", []),
    ("device Adc {", [("device", "keyword.other.declaration.aether"), ("Adc", "entity.name.type.aether")]),
    ("    reg SR @ 0x00: UInt32 read {", [("reg", "keyword.other.declaration.aether"), ("read", "storage.modifier.access.aether")]),
    ("        field eoc: Bool @ 1 write_only", [("field", "keyword.other.declaration.aether"), ("write_only", "storage.modifier.access.aether")]),
    ("    }", []),
    ("    reg DR @ 0x4C: UInt16 read_write", [("read_write", "storage.modifier.access.aether")]),
    ("}", []),
    ("let read = 1", [("read", "- storage.modifier.access.aether")]),
    ("packet Hk {", [("packet", "keyword.other.declaration.aether"), ("Hk", "entity.name.type.aether")]),
    ("    temp: Celsius as Int16 per 0.01 degC", [("per", "keyword.other.per.aether"), ("0.01", "constant.numeric.aether"),
        ("degC", "keyword.other.unit.aether")]),
    ("}", []),
    ("let per = 2", [("per", "- keyword.other.per.aether")]),
])

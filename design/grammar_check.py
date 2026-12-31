"""Check the proposed grammar v0.2 in M3_LANGUAGE_DESIGN.md.

- Every example in the document has exactly one parse.
- Random sentences made from the grammar have exactly one parse, so no ambiguity
  was found. This is evidence, not a proof.
- Every valid MVP program is still accepted, and some invalid texts are not.

Run from the repository root: python design/grammar_check.py [SENTENCES] [SEED]
"""
import json
import random
import re
import sys
from pathlib import Path

DOCUMENT = Path("design/M3_LANGUAGE_DESIGN.md")
KEYWORDS = set(
    "module use as fn let var return for in if else and or not true false match "
    "record enum Bool I64 F64 String Unit".split()
)
DEFERRED = set("async await with contract while break continue type intent".split())
CLASSES = ("identifier", "integer_literal", "float_literal", "string_literal")
TOKEN = re.compile(
    r"(?P<space>\s+|//[^\n]*)|(?P<float_literal>\d[\d_]*\.\d[\d_]*)|(?P<integer_literal>\d[\d_]*)"
    r'|(?P<string_literal>"(?:[^"\\\r\n]|\\["\\nrt])*")|(?P<word>[^\W\d_]\w*)|(?P<hole>_(?!\w))'
    r"|(?P<symbol>->|=>|\.\.|[=!<>]=|[-+*/%<>=(){}\[\]:;,.?])"
)


class Rejected(Exception):
    pass


def tokenize(text):
    """Returns (class or None, text) pairs."""
    tokens, at = [], 0
    while at < len(text):
        found = TOKEN.match(text, at)
        if not found:
            raise Rejected(f"invalid character {text[at]!r}")
        kind, word, at = found.lastgroup, found.group(), found.end()
        if kind == "space":
            continue
        if kind == "word":
            if word in DEFERRED:
                raise Rejected(f"deferred word {word}")
            kind = None if word in KEYWORDS else "identifier"
        tokens.append((kind if kind in CLASSES else None, word))
    return tokens


def read_grammar(text):
    """Turns EBNF into nested tuples: seq, alt, opt, rep, text, rule, not_next."""
    pattern = r'"[^"]*"|\?(?:[^?"]|"[^"]*")*\?(?=\s*;)|\w+|[=,|;()\[\]{}]'
    words = re.findall(pattern, text)
    at = 0

    def take(expected=None):
        nonlocal at
        word = words[at]
        assert expected is None or word == expected, f"{word} instead of {expected}"
        at += 1
        return word

    def alternatives():
        options = [sequence()]
        while words[at] == "|":
            take()
            options.append(sequence())
        return options[0] if len(options) == 1 else ("alt", *options)

    def sequence():
        parts = [part()]
        while words[at] == ",":
            take()
            parts.append(part())
        return parts[0] if len(parts) == 1 else ("seq", *parts)

    def part():
        word = take()
        for start, end, kind in (("[", "]", "opt"), ("{", "}", "rep"), ("(", ")", None)):
            if word == start:
                inside = alternatives()
                take(end)
                return (kind, inside) if kind else inside
        if word.startswith("?"):
            assert "next token is not" in word, word
            return ("not_next", *re.findall(r'"([^"]*)"', word))
        return ("text", word[1:-1]) if word.startswith('"') else ("rule", word)

    rules = {}
    while at < len(words):
        name = take()
        take("=")
        rules[name] = alternatives()
        take(";")
    return rules


class Parser:
    """Counts parses. For a part and a start, finds every end and how many ways lead
    there. Works because no rule of the grammar begins with itself."""

    def __init__(self, rules, tokens):
        self.rules, self.tokens, self.known, self.furthest = rules, tokens, {}, 0

    def ends(self, node, start):
        key = (id(node), start)
        if key not in self.known:
            self.known[key] = self.find(node, start)
        return self.known[key]

    def find(self, node, start):
        kind = node[0]
        if kind == "text" or kind == "rule" and node[1] in CLASSES:
            if start == len(self.tokens):
                return {}
            own, word = self.tokens[start]
            fits = word == node[1] if kind == "text" else own == node[1]
            if kind == "text" and own in ("string_literal", "integer_literal", "float_literal"):
                fits = False
            if fits:
                self.furthest = max(self.furthest, start + 1)
            return {start + 1: 1} if fits else {}
        if kind == "rule":
            return self.ends(self.rules[node[1]], start)
        if kind == "not_next":
            after = self.tokens[start][1] if start < len(self.tokens) else ""
            return {} if after in node[1:] else {start: 1}
        total = {}
        if kind == "alt":
            for option in node[1:]:
                for end, ways in self.ends(option, start).items():
                    total[end] = total.get(end, 0) + ways
            return total
        if kind in ("opt", "rep"):
            total[start] = 1
            for middle, ways in self.ends(node[1], start).items():
                rest = self.ends(node, middle) if kind == "rep" else {middle: 1}
                for end, more in rest.items():
                    total[end] = total.get(end, 0) + ways * more
            return total
        current = {start: 1}
        for part in node[1:]:
            following = {}
            for middle, ways in current.items():
                for end, more in self.ends(part, middle).items():
                    following[end] = following.get(end, 0) + ways * more
            current = following
        return current

    def count(self):
        return self.ends(("rule", "module"), 0).get(len(self.tokens), 0)

    def place(self):
        words = [word for _, word in self.tokens]
        return " ".join(words[max(0, self.furthest - 6) : self.furthest]) + " <here>"


def parses(rules, text):
    return Parser(rules, tokenize(text)).count()


WORDS = {
    "identifier": ["a", "b", "f", "unit", "currency", "Meter", "Some", "None"],
    "integer_literal": ["1"],
    "float_literal": ["2.5"],
    "string_literal": ['"s"'],
}


def sentence(rules, rng, budget=45):
    """Makes random tokens from the grammar, choosing short forms once they are many."""
    shortest = least(rules)
    out = []

    def make(node):
        kind = node[0]
        tired = len(out) > budget
        if kind == "text":
            out.append((None, node[1]))
        elif kind == "rule" and node[1] in CLASSES:
            out.append((node[1], rng.choice(WORDS[node[1]])))
        elif kind == "rule":
            make(rules[node[1]])
        elif kind == "seq":
            for part in node[1:]:
                make(part)
        elif kind == "alt":
            options = node[1:]
            make(min(options, key=shortest) if tired else rng.choice(options))
        elif kind == "opt" and not tired and rng.random() < 0.5:
            make(node[1])
        elif kind == "rep":
            while len(out) <= budget and rng.random() < 0.4:
                make(node[1])

    make(("rule", "module"))
    return out


def least(rules):
    """Returns a function that gives the least depth of rules a part needs."""
    depth = dict.fromkeys(rules, 99)

    def need(node):
        kind = node[0]
        if kind == "rule":
            return 0 if node[1] in CLASSES else 1 + depth[node[1]]
        if kind == "seq":
            return max(map(need, node[1:]))
        return min(map(need, node[1:])) if kind == "alt" else 0

    for _ in rules:
        for name, body in rules.items():
            depth[name] = min(depth[name], need(body))
    return need


def body(text):
    return f"module t; fn f() -> Unit {{ {text} }}"


INVALID = [
    "a = b = c;", "a + 1 = 2;", "f(a) = 1;", "a[1][2] = 3;", "a[0..1] = b;", "let a = [1, , 2];", "a[1, 2, 3];",
    "a[];", "f(a,);", "a < b < c;", "--a;", "match a { };", "match a { 1 => 2 };",
    "match a { Some(1) => 2 };", "match a { A(b) = 2 };", "if a { } else;", "for a, b in c { }",
    "for i in 0..1..2 { }", "var a;", "a.1;", "a?.;", "let _ = 1;", "a ? b : c;", "f(1 = 2);", "f(a = 1, 2);",
    "let a: Array<> = 1;", "let a: Array<F64 = 1;", "{ a };", "while a { }", "x += 1;",
]
VALID = [
    "if a { 1 } else { 2 } - 3", "if a { b = 1; } else { b = 2; } b = 3;", "if a { } -b",
    "if a { } else { } [1.0][0]", "match a { _ => { } } let b = 1;", "for a in b { } [1][0]",
    "let unit = 1; let currency = unit; unit = 2;", "a.b[1..2]?.c(d)?;", "-a[0] * b.c",
    "f(a = 1, b = c == 2);", "let a: Array<Quantity<F64, M / S * 1>, 3> = b;", "a[i + 1] = a[i];",
]


def main():
    sys.setrecursionlimit(20000)
    text = DOCUMENT.read_text("utf-8")
    rules = read_grammar(re.search(r"```ebnf\n(.*?)```", text, re.S)[1])
    used = set(re.findall(r"'rule', '(\w+)'", repr(rules)))
    problems = [f"undefined rule {r}" for r in used - set(rules) - set(CLASSES)]
    problems += [f"unused rule {r}" for r in set(rules) - used - {"module"}]
    assert not problems, problems

    def expect(name, source, wanted):
        try:
            parser = Parser(rules, tokenize(source))
            found, place = parser.count(), parser.place()
        except Rejected as reason:
            found, place = 0, str(reason)
        if found != wanted:
            problems.append(f"{name}: {found} parses instead of {wanted}; {place}")

    examples = re.findall(r"^### (.*?)\n```nexa\n(.*?)```", text, re.S | re.M)
    assert len(examples) == text.count("```nexa"), "an example has no heading"
    for heading, source in examples:
        expect(heading, source, 1)
        if "Preview 1" not in heading:
            problems.append(f"{heading}: no release tier")
    for source in VALID:
        expect(source, body(source), 1)
    for source in INVALID:
        expect(source, body(source), 0)
    print(f"{len(examples)} examples, {len(VALID)} valid and {len(INVALID)} invalid texts")

    # Programs that v0.1 parses must still parse. Report invalid ones that now do.
    kept, newly = 0, []
    for vector in json.loads(Path("test-vectors/TEST_VECTOR_REGISTRY.json").read_text("utf-8"))["vectors"]:
        if vector["tier"] != "MVP" or not vector["input"].endswith(".nx"):
            continue
        oracle = json.loads(Path(vector["expected"]).read_text("utf-8"))
        syntax_error = re.search("LEX|PARSE|FEATURE", str(oracle["expected_diagnostic_code"]))
        source = Path(vector["input"]).read_text("utf-8")
        if not syntax_error:
            expect(vector["vector_id"], source, 1)
            kept += 1
            continue
        try:
            if parses(rules, source):
                newly.append(vector["vector_id"])
        except Rejected:
            pass
    print(f"{kept} MVP programs keep one parse; no longer syntax errors: {', '.join(newly)}")

    count = int(sys.argv[1]) if len(sys.argv) > 1 else 3000
    rng = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    longest = refused = 0
    for _ in range(count):
        tokens = sentence(rules, rng)
        found = Parser(rules, tokens).count()
        # The generator ignores the look-ahead rule, so a few sentences are invalid.
        refused += found == 0
        longest = max(longest, len(tokens))
        if found > 1:
            problems.append(f"{found} parses: {' '.join(word for _, word in tokens)}")
            break
    print(f"{count} random sentences up to {longest} tokens, {refused} refused by look-ahead")
    assert refused < count / 4, "the generator hardly tests anything"

    for problem in problems:
        print("FAIL", problem)
    print("FAILED" if problems else "OK")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())

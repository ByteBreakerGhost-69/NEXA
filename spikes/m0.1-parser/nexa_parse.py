"""M0.1 feasibility spike: hand-written lexer and recursive-descent parser.

Covers one module, one typed function, and one arithmetic tail expression from
grammar v0.1 (PRD 02). Throwaway prototype, not the NEXA compiler.

Usage: python nexa_parse.py FILE
Exit codes: 0 parsed, 1 source diagnostic, 2 valid token outside the spike subset.
"""
import json
import sys
import unicodedata

GRAMMAR_VERSION = "0.1"
KEYWORDS = set("module use as fn let return for in if else and or not true false".split())
TYPES = set("Bool I64 F64 String Unit".split())
DEFERRED = set("async await with contract var while break continue type record enum intent".split())
SYMBOLS = ("->", "(", ")", "{", "}", ":", ";", ",", ".", "+", "-", "*", "/", "%")
# Grammar v0.1 tokens that this spike deliberately does not parse.
SPIKE_EXCLUDED = ("..", "==", "!=", "<=", ">=", "<", ">", "=", '"')
DIGITS = "0123456789"


class SourceError(Exception):
    """A diagnostic about the user's source. Offsets are UTF-8 bytes."""

    def __init__(self, code, stage, message, start, end):
        super().__init__(message)
        self.code, self.stage, self.message = code, stage, message
        self.start, self.end = start, end

    def diagnostic(self, file):
        return {
            "code": self.code, "severity": "error", "message": self.message,
            "stage": self.stage,
            "primary_span": {"file": file, "start": self.start, "end": self.end},
        }


class OutsideSpike(Exception):
    """Grammar v0.1 construct that the spike does not cover; not a verdict on the source."""


def lex(data):
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as e:
        raise SourceError("NEXA-LEX-0001", "lex", "Invalid UTF-8", e.start, e.end) from None
    tokens, i, byte = [], 0, 0  # i counts scalars, byte counts UTF-8 bytes
    while i < len(text):
        c, start = text[i], i
        if c in " \t\r\n":
            i, byte = i + 1, byte + 1
            continue
        if text.startswith("//", i):
            newline = text.find("\n", i)
            i = len(text) if newline < 0 else newline
            byte += len(text[start:i].encode())
            continue
        if c in DIGITS:
            while i < len(text) and (text[i] in DIGITS or text[i] == "_"):
                i += 1
            if text[i:i + 1] == "." and text[i + 1:i + 2] and text[i + 1] in DIGITS:
                raise OutsideSpike("float literal")
            kind = "int"
        elif c != "_" and c.isidentifier():
            while i < len(text) and ("a" + text[i]).isidentifier():
                i += 1
            kind = "ident"
        else:
            excluded = next((s for s in SPIKE_EXCLUDED if text.startswith(s, i)), None)
            if excluded:
                raise OutsideSpike(f"token {excluded}")
            kind = next((s for s in SYMBOLS if text.startswith(s, i)), None)
            if kind is None:
                raise SourceError("NEXA-LEX-0001", "lex", f"Invalid character {c!r}",
                                  byte, byte + len(c.encode()))
            i += len(kind)
        raw = text[start:i]
        end = byte + len(raw.encode())
        value = raw
        if kind == "ident":
            value = unicodedata.normalize("NFC", raw)
            if value in DEFERRED:
                raise SourceError("NEXA-FEATURE-0001", "lex",
                                  f"'{value}' is not available in the MVP", byte, end)
            if value in KEYWORDS or value in TYPES:
                kind = value
        tokens.append((kind, value, byte, end))
        byte = end
    return tokens


class Parser:
    def __init__(self, tokens, max_nesting):
        self.tokens, self.pos = tokens, 0
        self.max_nesting, self.depth = max_nesting, 0

    def kind(self):
        return self.tokens[self.pos][0] if self.pos < len(self.tokens) else None

    def fail(self, expected):
        if self.pos < len(self.tokens):
            _, value, start, end = self.tokens[self.pos]
            found = f"'{value}'"
        else:  # PRD 02 section 5.1: zero-width span after the last token
            start = end = self.tokens[-1][3] if self.tokens else 0
            found = "end of input"
        raise SourceError("NEXA-PARSE-0001", "parse",
                          f"Expected {expected}, found {found}", start, end)

    def take(self, kind, expected=None):
        if self.kind() != kind:
            self.fail(expected or f"'{kind}'")
        self.pos += 1
        return self.tokens[self.pos - 1]

    def module(self):
        start = self.take("module")[2]
        name = [self.take("ident", "identifier")[1]]
        while self.kind() == ".":
            self.pos += 1
            name.append(self.take("ident", "identifier")[1])
        self.take(";")
        if self.kind() == "use":
            raise OutsideSpike("use declaration")
        function = self.function()
        if self.kind() in ("fn", "use"):
            raise OutsideSpike("more than one declaration")
        if self.kind() is not None:
            self.fail("end of input")
        return {"kind": "Module", "span": [start, function["span"][1]],
                "name": ".".join(name), "declarations": [function]}

    def type_name(self):
        if self.kind() not in TYPES:
            self.fail("type name")
        return self.take(self.kind())[1]

    def function(self):
        start = self.take("fn")[2]
        name = self.take("ident", "identifier")[1]
        self.take("(")
        params = []
        while self.kind() != ")":
            if params:
                self.take(",", "',' or ')'")
            ident = self.take("ident", "parameter name")
            self.take(":")
            type_name = self.type_name()
            params.append({"kind": "Parameter", "span": [ident[2], self.tokens[self.pos - 1][3]],
                           "name": ident[1], "type": type_name})
        self.take(")")
        self.take("->")
        return_type = self.type_name()
        self.take("{")
        if self.kind() in ("let", "return", "for", "}"):
            raise OutsideSpike("block without a single tail expression")
        tail = self.additive()
        if self.kind() == ";":
            raise OutsideSpike("expression statement")
        end = self.take("}")[3]
        return {"kind": "Function", "span": [start, end], "name": name,
                "parameters": params, "return_type": return_type, "tail": tail}

    def binary(self, operators, operand):
        left = operand()
        while self.kind() in operators:
            op = self.take(self.kind())[1]
            right = operand()
            left = {"kind": "Binary", "span": [left["span"][0], right["span"][1]],
                    "op": op, "left": left, "right": right}
        return left

    def additive(self):
        return self.binary(("+", "-"), self.multiplicative)

    def multiplicative(self):
        return self.binary(("*", "/", "%"), self.unary)

    def unary(self):
        if self.kind() != "-":
            return self.primary()
        start = self.take("-")[2]
        operand = self.primary()
        return {"kind": "Unary", "span": [start, operand["span"][1]], "op": "-", "operand": operand}

    def primary(self):
        kind = self.kind()
        if kind == "int":
            _, value, start, end = self.take("int")
            return {"kind": "Integer", "span": [start, end], "text": value}
        if kind == "ident":
            _, value, start, end = self.take("ident")
            if self.kind() == "(":
                raise OutsideSpike("function call")
            return {"kind": "Name", "span": [start, end], "name": value}
        if kind == "(":
            _, _, start, end = self.take("(")
            self.depth += 1
            if self.depth > self.max_nesting:
                raise SourceError("NEXA-RESOURCE-0001", "parse",
                                  f"Nesting exceeds max_nesting_depth={self.max_nesting}", start, end)
            inner = self.additive()
            close = self.take(")")[3]
            self.depth -= 1
            return {**inner, "span": [start, close]}
        if kind in ("if", "not", "true", "false"):
            raise OutsideSpike(f"'{kind}' expression")
        self.fail("expression")


def parse(data, max_nesting=64):
    """Parse UTF-8 bytes to an AST, or raise SourceError / OutsideSpike."""
    return Parser(lex(data), max_nesting).module()


def summary(ast):
    def expr(e, nested=True):
        if e["kind"] == "Binary":
            s = expr(e["left"]) + e["op"] + expr(e["right"])
            return f"({s})" if nested else s
        if e["kind"] == "Unary":
            return "-" + expr(e["operand"])
        return e.get("name") or e["text"]

    f = ast["declarations"][0]
    types = ",".join(p["type"] for p in f["parameters"])
    return (f"module {ast['name']}; function {f['name']}({types})->{f['return_type']}; "
            f"tail expression {expr(f['tail'], nested=False)}")


def main(path):
    with open(path, "rb") as f:
        data = f.read()
    result = {"grammar_version": GRAMMAR_VERSION}
    try:
        ast = parse(data)
        result.update(status="parsed", summary=summary(ast), ast=ast)
        code = 0
    except SourceError as e:
        result.update(status="rejected", diagnostic=e.diagnostic(path.replace("\\", "/")))
        code = 1
    except OutsideSpike as e:
        result.update(status="outside_spike", reason=str(e))
        code = 2
    print(json.dumps(result, indent=2))
    return code


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python nexa_parse.py FILE")
    sys.exit(main(sys.argv[1]))

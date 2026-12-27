"""Display common GCC Arm C++ symbols from Itanium ABI encodings.

This parser is deliberately partial. Unrecognized, incomplete or oversized
names remain available in their original form. Never execute a tool on the
supplied name, and never use a label to decide which code to execute.
"""
import re


_BUILTIN = dict(v="void", b="bool", c="char", a="signed char", h="unsigned char",
                s="short", t="unsigned short", i="int", j="unsigned int", l="long",
                m="unsigned long", x="long long", y="unsigned long long",
                f="float", d="double", e="long double", z="...")
_QUALIFIER = dict(P="*", K=" const", R="&", O="&&", V=" volatile")
_OPERATOR = dict(cl="operator()", dl="operator delete", nw="operator new",
                 da="operator delete[]", na="operator new[]", ix="operator[]",
                 eq="operator==", ne="operator!=", aS="operator=")


def display(name):
    if not name.startswith("_Z") or len(name) > 4096 or not name.isascii():
        return name
    try:
        encoded, dot, clone = name[2:].partition(".")
        parser = _Parser(encoded)
        text = "vtable for " + parser.typ() if parser.take("TV") else parser.encoding()
        if parser.tail or len(text) > 4096:
            return name
        if dot:
            if not re.fullmatch(r"[a-z_]+\.\d+", clone):
                return name
            text += f" [clone .{clone}]"
        return text
    except (ValueError, KeyError, IndexError, RecursionError):
        return name


class _Parser:
    def __init__(self, tail):
        self.tail = tail
        self.subs = []
        self.params = []
        self.tokens = 192
        self.budget = 32768

    def take(self, prefix):
        if self.tail.startswith(prefix):
            self.tail = self.tail[len(prefix):]
            return True
        return False

    def expect(self, prefix):
        if not self.take(prefix):
            raise ValueError

    def step(self):
        self.tokens -= 1
        if self.tokens < 0:
            raise ValueError

    def bounded(self, text):
        # Bound amplification from repeated references, including nested ones.
        self.budget -= len(text)
        if self.budget < 0:
            raise ValueError
        return text

    def remember(self, text):
        self.subs.append(self.bounded(text))
        return text

    def number(self):
        digits = re.match(r"[0-9]{1,8}", self.tail)[0] if self.tail[:1].isdigit() else ""
        self.tail = self.tail[len(digits):]
        return digits

    def index(self):
        digits, sep, self.tail = self.tail.partition("_")
        if not sep or not re.fullmatch("[0-9A-Z]{0,4}", digits):
            raise ValueError
        return int(digits, 36) + 1 if digits else 0

    def encoding(self):
        label, const, params = self.name()
        if not self.tail or self.tail.startswith("E"):
            return label
        previous = self.params
        self.params = params or []
        result = self.typ() + " " if params is not None else ""
        args = self.arguments()
        self.params = previous
        return self.bounded(f"{result}{label}({args}){const}")

    def arguments(self):
        values = []
        while self.tail and not self.tail.startswith("E"):
            value = self.typ()
            if value:
                values.append(value)
        return "" if values == ["void"] else ", ".join(values)

    def name(self):
        self.step()
        if self.take("Z"):
            scope = self.encoding()
            self.expect("E")
            label, const, params = self.name()
            return self.bounded(scope + "::" + label), const, params
        nested = self.take("N")
        const = " const" if nested and self.take("K") else ""
        label, owner = "", ""
        while True:
            self.step()
            params = None
            substituted = False
            self.take("L")  # internal linkage
            if self.take("St"):
                label = "std"
            if self.take("S"):
                part = self.subs[self.index()]
                substituted = True
            elif self.take("Ut"):
                part = "{unnamed type#" + str(self.index()+1) + "}"
            elif self.take("Ul"):
                signature = self.arguments()
                self.expect("E")
                part = "{lambda(" + signature + ")#" + str(self.index()+1) + "}"
            elif owner and re.match("[CD][0123]", self.tail):
                part = ("~" if self.tail[0] == "D" else "") + owner
                self.tail = self.tail[2:]
            elif self.tail[:2] in _OPERATOR:
                part, self.tail = _OPERATOR[self.tail[:2]], self.tail[2:]
            else:
                n = int(self.number())
                if n <= 0 or n > len(self.tail):
                    raise ValueError
                part, self.tail = self.tail[:n], self.tail[n:]
                if part == "_GLOBAL__N_1":
                    part = "(anonymous namespace)"
                elif not re.fullmatch(r"[\w$]+", part):
                    raise ValueError
                owner = part
            label = self.bounded(label + "::" + part if label else part)
            if self.take("I"):
                self.remember(label)
                params = []
                while not self.take("E"):
                    params.append(self.typ())
                label = self.bounded(label + "<" + ", ".join(params) +
                                     (" >" if params and params[-1].endswith(">") else ">"))
            if not nested or self.take("E"):
                return label, const, params
            if not substituted:
                self.remember(label)

    def typ(self):
        self.step()
        key = self.tail[0]
        if key in _BUILTIN:
            self.tail = self.tail[1:]
            return _BUILTIN[key]
        if key in _QUALIFIER:
            self.tail = self.tail[1:]
            suffix = _QUALIFIER[key]
            if self.tail.startswith("F") and key in "PR":
                result = self.typ()
                return self.remember(result.replace(" (", " (" + suffix + ")(", 1))
            if self.tail.startswith("A") and key in "PR":
                return self.remember(self.typ().replace(" [", " (" + suffix + ") [", 1))
            return self.remember(self.typ() + suffix)
        if self.take("A"):
            n = int(self.params[self.index()] if self.take("T") else self.number())
            self.expect("_")
            base, _, dims = self.typ().partition(" [")
            return self.remember(f"{base} [{n}]" + ("[" + dims if dims else ""))
        if self.take("F"):
            result, args = self.typ(), self.arguments()
            self.expect("E")
            return self.remember(f"{result} ({args})")
        if self.take("L"):
            kind = self.typ()
            negative = self.take("n")
            value = str(int(self.number()) * (-1 if negative else 1))
            self.expect("E")
            if kind == "bool":
                return {"1": "true", "0": "false"}[value]
            suffix = {"int": "", "unsigned int": "u", "long": "l", "unsigned long": "ul"}
            return value + suffix[kind] if kind in suffix else f"({kind}){value}"
        if self.take("J"):
            args = self.arguments()
            self.expect("E")
            return self.bounded(args)
        if self.take("Dp"):
            return self.typ()
        if self.take("XT"):
            value = self.params[self.index()]
            self.expect("E")
            return self.bounded(value)
        if self.take("T"):
            return self.remember(self.params[self.index()])
        if not self.tail.startswith("St") and self.take("S"):
            return self.bounded(self.subs[self.index()])
        return self.remember(self.name()[0])

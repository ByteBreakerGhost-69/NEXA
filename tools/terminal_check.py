"""Drive the interactive session in a real pseudo-terminal and read its screen.

Uses ConPTY on Windows and pty elsewhere, with a small terminal emulator that
understands only the control sequences the session and ConPTY send.

Run from the repository root: python tools/terminal_check.py PATH_TO_NEXA
"""
import os
import re
import sys
import tempfile
import threading
import time
from pathlib import Path

COLUMNS, ROWS = 80, 30
ENTER, ESC, TAB, UP, DOWN = "\r", "\x1b", "\t", "\x1b[A", "\x1b[B"
CTRL_C, CTRL_D = "\x03", "\x04"


class Screen:
    """Enough of a terminal to know what the user sees."""

    TOKEN = re.compile(r"\x1b\[([?<>=]?)([\d;]*)([A-Za-z])|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[=>()78][B0]?|[\s\S]")

    def __init__(self):
        self.rows = [[" "] * COLUMNS for _ in range(ROWS)]
        self.y = self.x = 0
        self.rest = ""

    def feed(self, text):
        text = self.rest + text
        cut = text.rfind("\x1b")
        # Keep an unfinished sequence for the next read.
        if cut >= 0 and not re.match(r"\x1b(\[[?<>=]?[\d;]*[A-Za-z]|\][^\x07\x1b]*(\x07|\x1b\\)|[=>78])", text[cut:]):
            text, self.rest = text[:cut], text[cut:]
        else:
            self.rest = ""
        for token in self.TOKEN.finditer(text):
            if token[3]:
                self.control(token[1], [int(n or 0) for n in token[2].split(";")], token[3])
            elif not token[0].startswith("\x1b"):
                self.write(token[0])

    def scroll(self):
        if self.y >= ROWS:
            self.rows = self.rows[1:] + [[" "] * COLUMNS]
            self.y = ROWS - 1

    def write(self, c):
        if c == "\r":
            self.x = 0
        elif c == "\n":
            self.y += 1
            self.scroll()
        elif c == "\b":
            self.x = max(0, self.x - 1)
        elif c >= " ":
            if self.x >= COLUMNS:
                self.x, self.y = 0, self.y + 1
                self.scroll()
            self.rows[self.y][self.x] = c
            self.x += 1

    def control(self, private, numbers, kind):
        n = numbers[0]
        if private or kind in "mhlnct":
            return
        if kind == "A":
            self.y = max(0, self.y - max(n, 1))
        elif kind == "B":
            self.y = min(ROWS - 1, self.y + max(n, 1))
        elif kind == "C":
            self.x = min(COLUMNS - 1, self.x + max(n, 1))
        elif kind == "D":
            self.x = max(0, self.x - max(n, 1))
        elif kind == "G":
            self.x = max(n, 1) - 1
        elif kind == "H":
            self.y = min(max(n, 1), ROWS) - 1
            self.x = (max(numbers[1], 1) if len(numbers) > 1 else 1) - 1
        elif kind == "X":
            self.blank(self.y, self.x, self.x + max(n, 1))
        elif kind == "K":
            self.blank(self.y, 0 if n else self.x, self.x + 1 if n == 1 else COLUMNS)
        elif kind == "J":
            first = 0 if n in (2, 3) else self.y
            if first == self.y:
                self.blank(self.y, self.x, COLUMNS)
                first += 1
            for y in range(first, ROWS):
                self.blank(y, 0, COLUMNS)
        else:
            raise NotImplementedError(f"control sequence {kind!r} {numbers}")

    def blank(self, y, start, end):
        for x in range(start, min(end, COLUMNS)):
            self.rows[y][x] = " "

    def text(self):
        return "\n".join("".join(r).rstrip() for r in self.rows).rstrip()

    def before_cursor(self):
        return "".join(self.rows[self.y][: self.x])


class PosixTerminal:
    def __init__(self, program, folder, environment):
        import fcntl
        import pty
        import struct
        import termios

        self.process, self.handle = pty.fork()
        if self.process == 0:
            os.chdir(folder)
            os.execve(program, [program], environment)
        fcntl.ioctl(self.handle, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLUMNS, 0, 0))
        self.code = None

    def read(self):
        try:
            return os.read(self.handle, 65536)
        except OSError:
            return b""

    def write(self, data):
        os.write(self.handle, data)

    def exit_code(self):
        if self.code is None:
            done, status = os.waitpid(self.process, os.WNOHANG)
            if done:
                self.code = os.waitstatus_to_exitcode(status)
        return self.code

    def close(self):
        if self.exit_code() is None:
            os.kill(self.process, 9)


class WindowsTerminal:
    def __init__(self, program, folder, environment):
        import ctypes
        from ctypes import wintypes as w

        self.ctypes, k = ctypes, ctypes.WinDLL("kernel32", use_last_error=True)
        self.k = k

        class StartupInfo(ctypes.Structure):
            _fields_ = [("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR),
                        ("title", w.LPWSTR), ("numbers", w.DWORD * 8), ("show", w.WORD),
                        ("reserved2", w.WORD), ("reserved3", ctypes.c_void_p),
                        ("input", w.HANDLE), ("output", w.HANDLE), ("error", w.HANDLE),
                        ("attributes", ctypes.c_void_p)]

        class ProcessInfo(ctypes.Structure):
            _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE),
                        ("process_id", w.DWORD), ("thread_id", w.DWORD)]

        def need(ok):
            if not ok:
                raise ctypes.WinError(ctypes.get_last_error())

        pointer = ctypes.byref
        in_read, self.input, self.output, out_write = (w.HANDLE() for _ in range(4))
        need(k.CreatePipe(pointer(in_read), pointer(self.input), None, 0))
        need(k.CreatePipe(pointer(self.output), pointer(out_write), None, 0))
        self.console = ctypes.c_void_p()
        k.CreatePseudoConsole.argtypes = [w.DWORD, w.HANDLE, w.HANDLE, w.DWORD, ctypes.c_void_p]
        k.CreatePseudoConsole.restype = ctypes.c_long
        size = ROWS << 16 | COLUMNS
        assert k.CreatePseudoConsole(size, in_read, out_write, 0, pointer(self.console)) == 0
        length = ctypes.c_size_t()
        k.InitializeProcThreadAttributeList(None, 1, 0, pointer(length))
        self.attributes = ctypes.create_string_buffer(length.value)
        need(k.InitializeProcThreadAttributeList(self.attributes, 1, 0, pointer(length)))
        k.UpdateProcThreadAttribute.argtypes = [ctypes.c_void_p, w.DWORD, ctypes.c_size_t,
                                                ctypes.c_void_p, ctypes.c_size_t,
                                                ctypes.c_void_p, ctypes.c_void_p]
        need(k.UpdateProcThreadAttribute(self.attributes, 0, 0x20016, self.console,
                                         ctypes.sizeof(self.console), None, None))
        start = StartupInfo(cb=ctypes.sizeof(StartupInfo))
        start.attributes = ctypes.addressof(self.attributes)
        # Without this, the child would inherit our own redirected streams.
        start.numbers[7] = 0x100
        self.info = ProcessInfo()
        block = ctypes.create_unicode_buffer(
            "".join(f"{n}={v}\0" for n, v in environment.items()) + "\0")
        command = ctypes.create_unicode_buffer(f'"{program}"')
        need(k.CreateProcessW(None, command, None, None, False, 0x80000 | 0x400, block,
                              str(folder), pointer(start), pointer(self.info)))
        k.CloseHandle(in_read)
        k.CloseHandle(out_write)

    def read(self):
        data = self.ctypes.create_string_buffer(65536)
        count = self.ctypes.c_ulong()
        ok = self.k.ReadFile(self.output, data, len(data), self.ctypes.byref(count), None)
        return data.raw[: count.value] if ok else b""

    def write(self, data):
        count = self.ctypes.c_ulong()
        self.k.WriteFile(self.input, data, len(data), self.ctypes.byref(count), None)

    def exit_code(self):
        code = self.ctypes.c_ulong()
        self.k.GetExitCodeProcess(self.info.process, self.ctypes.byref(code))
        return None if code.value == 259 else code.value

    def close(self):
        if self.exit_code() is None:
            self.k.TerminateProcess(self.info.process, 1)
        self.k.ClosePseudoConsole(self.console)


class Session:
    def __init__(self, program, folder, **extra):
        environment = {**os.environ, "TERM": "xterm-256color", **extra}
        kind = WindowsTerminal if sys.platform == "win32" else PosixTerminal
        self.terminal = kind(program, folder, environment)
        self.screen, self.lock, self.raw = Screen(), threading.Lock(), ""
        threading.Thread(target=self.collect, daemon=True).start()

    def collect(self):
        pending = b""
        while data := self.terminal.read():
            pending += data
            text = pending.decode("utf-8", "ignore")
            # Keep the bytes of a character that has not arrived completely.
            pending = pending[len(text.encode()):] if len(pending) - len(text.encode()) < 4 else b""
            with self.lock:
                self.raw += text
                self.screen.feed(text)

    def press(self, *keys):
        for key in keys:
            # Separate keys, so that they do not look like pasted text.
            for part in [key] if key.startswith("\x1b") else key:
                self.terminal.write(part.encode())
                time.sleep(0.02)

    def shows(self, *texts, gone=()):
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            with self.lock:
                screen = self.screen.text()
            if all(t in screen for t in texts) and not any(t in screen for t in gone):
                return screen
            time.sleep(0.02)
        raise AssertionError(f"expected {texts} without {gone} on:\n{screen}")

    def ends(self, code):
        deadline = time.monotonic() + 15
        while self.terminal.exit_code() is None and time.monotonic() < deadline:
            time.sleep(0.02)
        assert self.terminal.exit_code() == code, f"exit code {self.terminal.exit_code()}"


def check(program, folder):
    (folder / "good.nx").write_text("module a; fn triple(x: I64) -> I64 { x * 3 }\nfn main() -> I64 { triple(14) }")
    (folder / "bad.nx").write_text("module a; fn main() -> I64 { 1 / 0 }")
    s = Session(program, folder)
    try:
        s.shows("NEXA 0.", "Type an expression", "? for shortcuts")

        s.press("6 * 7", ENTER)
        s.shows("> 6 * 7", "└ 42  I64")
        s.press("let x = 1.5", ENTER, "x * 2.0", ENTER)
        s.shows("└ x = 1.5", "└ 3.0  F64")

        # An error, shown against the input.
        s.press("1 + true", ENTER)
        s.shows("error[NEXA-TYPE-0001]", "1 | 1 + true", "^^^^")

        # Open brackets continue on the next line.
        s.press("fn twice(n: I64) -> I64 {", ENTER, "n * 2 }", ENTER)
        s.shows("└ defined twice(I64) -> I64")
        s.press("tw", TAB, "(4)", ENTER)
        s.shows("> twice(4)", "└ 8  I64")

        # History, and a change in the middle of the text.
        s.press(UP, "\x1b[D", "1", ENTER)
        s.shows("> twice(41)", "└ 82  I64")

        # The command menu appears while typing and disappears afterwards.
        s.press("/")
        s.shows("> /help", "/check", "Run a program")
        s.press("r")
        s.shows("> /run", gone=["/check  "])
        s.press(ENTER)
        s.shows("> /run", "bad.nx", "good.nx")
        s.press(DOWN, ENTER)
        s.shows("> /run good.nx", "└ 42  I64", "? for shortcuts")
        s.press("/run bad.nx", ENTER)
        s.shows("NEXA-ARITH-0002", "bad.nx:1:30")
        s.press("/load good.nx", ENTER, "triple(5)", ENTER)
        s.shows("└ defined triple(I64) -> I64", "└ 15  I64")

        # A long run can be stopped, and the session goes on.
        s.press("for i in 0..90000000 { }", ENTER)
        s.shows("Running...", "Esc to stop")
        s.press(ESC)
        s.shows("The run was stopped", gone=["Running..."])
        s.press("x", ENTER)
        s.shows("└ 1.5  F64")

        # Pasted lines stay one input.
        s.terminal.write(b"let p = 2;\rlet q = 3;\rp + q")
        time.sleep(0.3)
        s.press(ENTER)
        s.shows("└ p = 2", "└ q = 3", "└ 5  I64")

        s.press("/save kept", ENTER)
        s.shows("└ saved as kept.nx", "the variables were not saved")
        s.press("/fmt good.nx", ENTER)
        s.shows("└ formatted good.nx")
        s.press("/clear", ENTER)
        s.shows("NEXA 0.", gone=["saved as"])
        s.press("x", ENTER)
        s.shows("Unknown variable 'x'")

        s.press("abc", CTRL_C, CTRL_C)
        s.shows("Press Ctrl+C again", gone=["> abc"])
        s.press(CTRL_C)
        s.ends(0)
    finally:
        s.terminal.close()
    kept = (folder / "kept.nx").read_text()
    assert "fn twice(" in kept and "fn triple(" in kept and "let" not in kept
    assert (folder / "good.nx").read_text().startswith("module a;\n\nfn triple")

    s = Session(program, folder, NO_COLOR="1")
    try:
        s.shows("NEXA 0.")
        s.press("/exit", ENTER)
        s.ends(0)
    finally:
        s.terminal.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as place:
        check(str(Path(sys.argv[1]).resolve()), Path(place))
    print("OK")

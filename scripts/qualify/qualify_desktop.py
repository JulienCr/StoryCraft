#!/usr/bin/env python3
"""Scripted French writing session against the desktop app, over the control socket.

Stdlib only. Launches the app with `--control <port>` and an isolated, real temp config dir
(an empty SCRIPTCRAFT_CONFIG_DIR would disable the key file), drives it through `ui.text` /
`ui.key` / `engine.execute`, prints a results table and exits non-zero if any check failed.

    python scripts/qualify/qualify_desktop.py [--exe PATH] [--port 7991] [--out DIR] [--profile debug|release]
"""
import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import unicodedata
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
EXE_NAME = "scriptcraft.exe" if os.name == "nt" else "scriptcraft"

ACCENTS = "\u00e9 \u00e8 \u00ea \u00e0 \u00e7 \u0153 \u00c9 \u00ab \u00bb \u2019 \u2026 \u2014"
HEADING = "INT. CAF\u00c9 DE LA GARE - NUIT"
ACTION = "\u00c9lise entre \u00e0 l\u2019heure : \u00ab \u00e7a sent le caf\u00e9 br\u00fbl\u00e9 \u00bb\u2026 " + ACCENTS
CUE = "\u00c9LISE"
DIALOGUE = "O\u00f9 est pass\u00e9 mon \u0153uf ? \u00c7a m\u2019\u00e9tonne\u2026 \u2014 \u00ab vraiment \u00bb"
PAREN = "(\u00e0 voix basse)"
TRANSITION = "FONDU AU NOIR :"
COMBINING = "cafe\u0301"  # "cafe" + U+0301, must stay decomposed and be one grapheme to delete
EMOJI = "\U0001F600"
EMOJI_LINE = f"Fin {EMOJI} {COMBINING}"


class Failure(Exception):
    pass


class Client:
    def __init__(self, port, key):
        self.key = key
        self.n = 0
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=60)
        self.f = self.sock.makefile("rw", encoding="utf-8", newline="\n")

    def call(self, method, **params):
        self.n += 1
        self.f.write(json.dumps({"id": self.n, "key": self.key, "method": method, "params": params}) + "\n")
        self.f.flush()
        reply = json.loads(self.f.readline())
        if not reply.get("ok"):
            raise Failure(f"{method} {params!r}: {reply.get('error')}")
        return reply["result"]

    def key_press(self, key, **mods):
        self.call("ui.key", key=key, **mods)
        self.settle()

    def type(self, text):
        self.call("ui.text", text=text)
        self.settle()

    def settle(self, delay=0.25):
        time.sleep(delay)  # synthetic events are consumed on the next egui frame

    def doc(self):
        return self.call("document.inspect", count=500)

    def texts(self):
        return [(p["element"], p["text"]) for p in self.doc()["paragraphs"]]


class Report:
    def __init__(self):
        self.rows = []

    def check(self, name, fn, known=None):
        """`known` is an anomaly id: a failure is then ANOM (reproduced), not FAIL, unless --strict."""
        status = "ANOM" if known else "FAIL"
        tag = f"[{known}] " if known else ""
        try:
            evidence = fn()
            self.rows.append((name, "OK", str(evidence or "")))
        except Failure as e:
            self.rows.append((name, status, tag + str(e)))
        except AssertionError as e:
            self.rows.append((name, status, tag + (str(e) or "assertion")))
        except Exception as e:  # keep running: one broken step must not hide the others
            self.rows.append((name, status, f"{tag}{type(e).__name__}: {e}"))

    def info(self, name, text):
        self.rows.append((name, "INFO", text))

    def print(self, strict=False):
        w = max(len(r[0]) for r in self.rows)
        print("\n" + "=" * 100)
        for name, status, ev in self.rows:
            ev = ev.encode("ascii", "backslashreplace").decode()
            print(f"{status:5} {name:<{w}}  {ev[:160]}")
        print("=" * 100)
        bad = sum(1 for r in self.rows if r[1] == "FAIL" or (strict and r[1] == "ANOM"))
        anom = sum(1 for r in self.rows if r[1] == "ANOM")
        print(f"{len(self.rows)} rows, {bad} failed, {anom} known anomalies reproduced (--strict makes them fail)")
        return bad


def need(cond, msg):
    if not cond:
        raise AssertionError(msg)


def nfc(s):
    return unicodedata.normalize("NFC", s)


def read_os_clipboard():
    """Windows only: the OS clipboard text, or None where it cannot be read."""
    if os.name != "nt":
        return None
    r = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw"],
        capture_output=True,
        timeout=20,
    )
    return r.stdout.decode("utf-8", "replace").replace("\r\n", "\n").rstrip("\n") if r.returncode == 0 else None


def set_os_clipboard(text):
    if os.name != "nt":
        return False
    r = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "[Console]::InputEncoding=[Text.Encoding]::UTF8; $input | Set-Clipboard"],
        input=text.encode("utf-8"),
        capture_output=True,
        timeout=20,
    )
    return r.returncode == 0


def run(args):
    profile = args.profile
    exe = Path(args.exe) if args.exe else REPO / "target" / profile / EXE_NAME
    if not exe.exists():
        sys.exit(f"app binary not found: {exe} (build it: cargo build --locked -p scriptcraft{' --release' if profile == 'release' else ''})")
    out = Path(args.out or tempfile.mkdtemp(prefix="sc_qualify_out_"))
    out.mkdir(parents=True, exist_ok=True)
    cfg = Path(tempfile.mkdtemp(prefix="sc_qualify_cfg_"))
    env = dict(os.environ, SCRIPTCRAFT_CONFIG_DIR=str(cfg))
    env.pop("SCRIPTCRAFT_CONTROL_KEY", None)
    proc = subprocess.Popen([str(exe), "--new", "--control", str(args.port)], env=env)
    report = Report()
    try:
        keyfile = cfg / "data" / f"control-key.local-{args.port}"
        for _ in range(150):
            if keyfile.exists() and proc.poll() is None:
                break
            time.sleep(0.2)
        if proc.poll() is not None or not keyfile.exists():
            sys.exit(f"app did not start (exit {proc.poll()}); is port {args.port} free?")
        lines = keyfile.read_text().splitlines()
        client = Client(args.port, lines[0])
        report.info("setup", f"exe={exe.name} pid={lines[1]} config={cfg}")
        time.sleep(1.0)
        session(client, report, out, proc, keyfile)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                proc.kill()
        shutil.rmtree(cfg, ignore_errors=True)
    bad = report.print(args.strict)
    (out / "results.json").write_text(json.dumps(report.rows, indent=1))
    print(f"artifacts: {out}")
    return 1 if bad else 0


def session(c, report, out, proc, keyfile):
    shots = out / "shots"
    shots.mkdir(exist_ok=True)

    def shot(name):
        c.settle(0.5)
        c.call("ui.screenshot", path=str(shots / f"{name}.png"))
        return f"{name}.png"

    # --- writing session -------------------------------------------------------------------
    def start():
        c.type(HEADING)
        d = c.texts()
        need(d == [("sceneHeading", HEADING)], f"got {d}")
        return "scene heading kept verbatim"

    report.check("heading: accented capital typed in a scene heading", start)

    def action():
        c.key_press("Enter")
        need(c.doc()["element"] == "action", f"element after Enter on a heading: {c.doc()['element']}")
        c.type(ACTION)
        need(c.texts()[-1] == ("action", ACTION), f"got {c.texts()[-1]}")
        return "Enter -> action; accents \u00e9 \u00e8 \u00ea \u00e0 \u00e7 \u0153 \u00ab \u00bb \u2019 \u2026 \u2014 kept"

    report.check("action: Enter after heading, French punctuation", action)

    def cue():
        c.key_press("Enter")
        c.key_press("Tab")
        el = c.doc()["element"]
        need(el == "character", f"Tab on an empty action gave {el}")
        c.type(CUE)
        need(c.texts()[-1] == ("character", CUE), f"got {c.texts()[-1]}")
        return "Enter, Tab -> character"

    report.check("character cue: Tab flow", cue)

    def dialogue():
        c.key_press("Enter")
        el = c.doc()["element"]
        need(el == "dialogue", f"Enter after a cue gave {el}")
        c.type(DIALOGUE)
        need(c.texts()[-1] == ("dialogue", DIALOGUE), f"got {c.texts()[-1]}")
        return "Enter -> dialogue"

    report.check("dialogue: Enter after cue", dialogue)

    def paren():
        c.key_press("Enter")
        c.key_press("Enter")
        c.call("engine.execute", command="element.parenthetical", params={})
        c.settle()
        need(c.doc()["element"] == "parenthetical", f"element {c.doc()['element']}")
        c.type("\u00e0 voix basse")
        last = c.texts()[-1]
        need(last == ("parenthetical", PAREN), f"got {last}")
        return "parenthetical wrapped in ( ) automatically"

    report.check("parenthetical (element command)", paren)

    def transition():
        c.key_press("Enter")
        c.call("engine.execute", command="element.transition", params={})
        c.settle()
        c.type(TRANSITION)
        need(c.texts()[-1] == ("transition", TRANSITION), f"got {c.texts()[-1]}")
        return "transition"

    report.check("transition", transition)

    def emoji_combining():
        c.key_press("Enter")
        c.call("engine.execute", command="element.action", params={})
        c.settle()
        c.type(EMOJI_LINE)
        got = c.texts()[-1][1]
        need(got == EMOJI_LINE, f"emoji/combining mangled: {got!r}")
        need(got.endswith("e\u0301"), "U+0301 was normalised away (NFC) at typing time")
        return "emoji U+1F600 and e+U+0301 kept as typed (no normalisation)"

    report.check("emoji and combining sequence typed", emoji_combining)
    before_scratch = c.texts()

    def scratch_backspace(label, text, expect_after):
        """Type `text` in a scratch paragraph, press Backspace once, return (ok, got)."""
        c.key_press("Enter")
        c.type(text)
        c.key_press("Backspace")
        got = c.texts()[-1][1]
        c.call("engine.execute", command="select.para", params={"para": len(c.texts()) - 1})
        c.key_press("Backspace")
        c.key_press("Backspace")
        return got == expect_after, got

    # Backspace is documented nowhere as grapheme-aware; a French user pasting decomposed text
    # (macOS file names, some keyboards) or emoji sequences expects one cluster per press.
    for label, text, want in [
        ("single emoji", "A" + EMOJI, "A"),
        ("e + U+0301", "A" + COMBINING, "Acaf"),
        ("ZWJ family emoji", "A\U0001f468\u200d\U0001f469\u200d\U0001f467", "A"),
        ("flag (two regional indicators)", "A\U0001f1eb\U0001f1f7", "A"),
    ]:
        def one(label=label, text=text, want=want):
            ok, got = scratch_backspace(label, text, want)
            need(ok, f"one Backspace left {got!r}, expected {want!r}")
            return "one Backspace removes the whole cluster"

        report.check(f"Backspace removes one grapheme: {label}", one, known="A1" if label != "single emoji" else None)

    def scratch_clean():
        need(c.texts() == before_scratch, f"scratch not removed: {c.texts()[-2:]}")
        return "scratch paragraphs removed"

    report.check("scratch cleanup", scratch_clean)
    shot("01-session")

    # --- structure / undo / redo -----------------------------------------------------------
    expected = c.texts()

    def undo_redo_keys():
        pre = c.texts()
        c.key_press("Enter")
        c.type("Une ligne de plus \u00e0 annuler.")
        grew = c.texts()
        need(grew != pre and len(grew) == len(pre) + 1, "line not added")
        n_undo = 0
        while c.texts() != pre and n_undo < 8:
            c.key_press("Z", cmd=True)
            n_undo += 1
        need(c.texts() == pre, f"Ctrl+Z x{n_undo} did not restore the pre-edit document")
        n_redo = 0
        while c.texts() != grew and n_redo < 8:
            c.key_press("Y", cmd=True)
            n_redo += 1
        need(c.texts() == grew, f"Ctrl+Y x{n_redo} did not restore the edited document")
        for _ in range(n_undo):
            c.key_press("Z", cmd=True)
        need(c.texts() == pre, "final undo did not return to the baseline")
        return f"Ctrl+Z x{n_undo} restored the pre-edit state, Ctrl+Y x{n_redo} restored the edit"

    report.check("undo / redo through the keyboard (Ctrl+Z, Ctrl+Y)", undo_redo_keys)

    def undo_redo_commands():
        pre = c.texts()
        need(pre == expected, "baseline drifted before the undo test")
        c.call("engine.execute", command="select.all", params={})
        c.type("X")
        changed = c.texts()
        need(changed != pre, "typing over a selection did not change the document")
        c.call("engine.execute", command="edit.undo", params={})
        undone = c.texts()
        need(undone == pre, f"edit.undo did not restore the pre-change document ({len(pre)} vs {len(undone)} paragraphs)")
        c.call("engine.execute", command="edit.redo", params={})
        need(c.texts() == changed, "edit.redo did not restore the changed document")
        c.call("engine.execute", command="edit.undo", params={})
        need(c.texts() == pre, "second undo did not return to the baseline")
        return "select-all + type: undo restores the original, redo the change, undo the original again"

    report.check("undo / redo through commands (edit.undo, edit.redo)", undo_redo_commands)

    # --- clipboard -------------------------------------------------------------------------
    def copy_paste():
        base = c.texts()
        c.call("engine.execute", command="select.text", params={"text": "caf\u00e9 br\u00fbl\u00e9"})
        copied = c.call("engine.execute", command="edit.copy", params={})
        need(copied.get("text") == "caf\u00e9 br\u00fbl\u00e9", f"copy returned {copied!r}")
        c.call("engine.execute", command="select.all", params={})
        c.call("engine.execute", command="edit.copy", params={})
        c.call("engine.execute", command="select.para", params={"para": len(base) - 1})
        c.call("engine.execute", command="edit.copy", params={})
        c.key_press("End", cmd=True)
        c.key_press("Enter")
        c.call("engine.execute", command="edit.paste", params={"text": "Coll\u00e9 : \u00ab \u00e9\u00e8\u00ea \u00bb \u0153 \U0001F600"})
        c.settle()
        last = c.texts()[-1][1]
        need("Coll\u00e9 : \u00ab \u00e9\u00e8\u00ea \u00bb \u0153 \U0001F600" in last, f"paste lost characters: {last!r}")
        return "edit.copy returned the selected accented text; edit.paste kept accents and emoji"

    report.check("copy / paste through commands", copy_paste)

    def copy_paste_multi():
        base = c.texts()
        c.call("engine.execute", command="select.all", params={})
        copied = c.call("engine.execute", command="edit.copy", params={})
        need(copied.get("format") == "fountain" and copied.get("paragraphs") == len(base), f"{copied.get('format')} {copied.get('paragraphs')}")
        c.key_press("End", cmd=True)
        c.key_press("Enter")
        c.call("engine.execute", command="edit.paste", params={"text": copied["text"]})
        c.settle()
        now = c.texts()
        need(len(now) >= 2 * len(base), f"{len(base)} -> {len(now)} paragraphs")
        need([e for e, _ in now[: len(base)]] == [e for e, _ in base], "original changed")
        tail = now[-len(base):]
        need(tail == base, f"pasted elements/text differ: {diff(base, tail)}")
        for _ in range(3):
            c.call("engine.execute", command="edit.undo", params={})
        return f"copy of {len(base)} paragraphs pasted back with elements and accents"

    report.check("copy / paste of several paragraphs (Fountain, elements kept)", copy_paste_multi)

    report.info(
        "OS clipboard (Ctrl+C / Ctrl+V)",
        "non verifie en automatique: ui.key injects Key events, the app only copies/pastes on egui Copy/Paste events "
        "(canvas.rs:170-180) that winit emits from the real OS shortcut. See manual checklist.",
    )

    shot("02-after-clipboard")

    # --- save / reopen / compare -----------------------------------------------------------
    work = Path(tempfile.mkdtemp(prefix="sc_qualify_files_"))
    fountain = work / "s\u00e9ance-\u00e9t\u00e9.fountain"  # accented file name on purpose
    snapshot = {}

    def drop_trailing_blank():
        # an empty last paragraph is not written to a file, so it cannot round-trip
        while c.texts()[-1][1] == "":
            c.key_press("End", cmd=True)
            c.key_press("Backspace")

    def save_fountain():
        drop_trailing_blank()
        snapshot["texts"] = c.texts()
        r = c.call("engine.execute", command="file.saveAs", params={"path": str(fountain)})
        need(fountain.exists(), "file missing")
        raw = fountain.read_bytes()
        text = raw.decode("utf-8")
        need(HEADING in text and "\u0153uf" in text and EMOJI in text, "accents or emoji missing from the file")
        need("e\u0301" in text, "combining sequence lost in the Fountain file")
        need(c.doc()["dirty"] is False, "document still dirty after Save As")
        return f"{fountain.name}: {len(raw)} bytes, format={r.get('format')}, BOM={'yes' if raw.startswith(b'\xef\xbb\xbf') else 'no'}"

    report.check("save as Fountain (accented file name, UTF-8)", save_fountain)

    def reopen():
        r = c.call("engine.execute", command="file.new", params={})
        need("pending" not in r, f"file.new was held back by a dialog: {r}")
        c.settle()
        need(len(c.texts()) <= 1, "file.new did not empty the document")
        r = c.call("engine.execute", command="file.open", params={"path": str(fountain)})
        need("pending" not in r, f"open was held back by a dialog: {r}")
        c.settle()
        now = c.texts()
        need(now == snapshot["texts"], diff(snapshot["texts"], now))
        return f"{len(now)} paragraphs identical (element and text) after file.new + file.open"

    report.check("close and reopen: identical document", reopen)

    def reopen_dirty_flag():
        need(c.doc()["dirty"] is False, "freshly opened document is dirty")
        c.type("x")
        need(c.doc()["dirty"] is True, "dirty not set after typing")
        c.key_press("Backspace")
        return "dirty flag false after open, true after typing"

    report.check("dirty flag", reopen_dirty_flag)
    shot("03-reopened")

    # --- exports ---------------------------------------------------------------------------
    pdf = work / "export-s\u00e9ance.pdf"
    fdx = work / "export-s\u00e9ance.fdx"

    def export_pdf():
        c.call("engine.execute", command="file.exportPdf", params={"path": str(pdf)})
        raw = pdf.read_bytes()
        need(raw[:5] == b"%PDF-", f"header {raw[:8]!r}")
        need(raw.rstrip()[-5:] == b"%%EOF", f"trailer {raw.rstrip()[-8:]!r}")
        need(len(raw) > 2000, f"only {len(raw)} bytes")
        return f"{pdf.name}: {len(raw)} bytes, starts with %PDF-, ends with %%EOF"

    report.check("export PDF", export_pdf)

    def export_fdx():
        c.call("engine.execute", command="file.exportFdx", params={"path": str(fdx)})
        raw = fdx.read_bytes()
        need(b"<FinalDraft" in raw, "no <FinalDraft root")
        need("\u0153uf".encode() in raw, "accents missing in FDX")
        return f"{fdx.name}: {len(raw)} bytes, <FinalDraft root, UTF-8 accents present"

    report.check("export FDX", export_fdx)

    def reimport_fdx():
        # the previous check left the document dirty; file.new would only return {"pending"}
        c.call("engine.execute", command="file.save", params={})
        need(c.doc()["dirty"] is False, "document still dirty after save")
        r = c.call("engine.execute", command="file.new", params={})
        need("pending" not in r, f"file.new was held back by a dialog: {r}")
        c.settle()
        need(len(c.texts()) <= 1, "file.new did not empty the document")
        r = c.call("engine.execute", command="file.open", params={"path": str(fdx)})
        need("pending" not in r, f"file.open was held back by a dialog: {r}")
        c.settle()
        now = c.texts()
        want = snapshot["texts"]
        need(len(now) == len(want), f"{len(want)} paragraphs -> {len(now)}")
        bad = [(a, b) for a, b in zip(want, now) if a != b]
        if bad:
            nfc_only = all(a[0] == b[0] and nfc(a[1]) == nfc(b[1]) for a, b in bad)
            raise AssertionError(
                ("only Unicode normalisation differs: " if nfc_only else "content differs: ") + f"{bad[0][0]!r} -> {bad[0][1]!r}"
            )
        return f"FDX re-imported: {len(now)} paragraphs, elements and text identical"

    report.check("FDX re-imports identically", reimport_fdx)

    def export_fountain_roundtrip():
        f2 = work / "copy.fountain"
        c.call("engine.execute", command="file.exportFountain", params={"path": str(f2)})
        need(f2.read_bytes() == fountain.read_bytes(), "Export Fountain differs from Save As")
        return "export Fountain written"

    report.check("export Fountain", export_fountain_roundtrip)

    def pdf_reopen_ui():
        # the PDF text must contain the accents (selectable text, embedded font)
        raw = pdf.read_bytes()
        need(b"/ToUnicode" in raw or b"/Type0" in raw or b"/TrueType" in raw, "no embedded font / ToUnicode map")
        return "PDF carries an embedded font"

    report.check("PDF has an embedded font", pdf_reopen_ui)

    # --- UI state --------------------------------------------------------------------------
    def views():
        for v in ("outline", "cards", "page"):
            c.call("engine.execute", command=f"ui.view.{v}", params={})
            c.settle(0.4)
            need(c.call("ui.inspect")["view"] == v, f"view is not {v}")
        c.call("engine.execute", command="ui.theme.dark", params={})
        c.settle(0.4)
        need(c.call("ui.inspect")["dark"] is True, "dark theme not applied")
        shot("04-dark")
        c.call("engine.execute", command="ui.theme.light", params={})
        c.settle(0.3)
        return "page / outline / cards views and dark theme switch"

    report.check("views and theme", views)

    def screenshot_valid():
        p = shots / "01-session.png"
        raw = p.read_bytes()
        need(raw[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG")
        w = int.from_bytes(raw[16:20], "big")
        h = int.from_bytes(raw[20:24], "big")
        return f"01-session.png {w}x{h} ({len(raw)//1024} KiB)"

    report.check("screenshots are valid PNGs", screenshot_valid)

    def window_scale():
        i = c.call("ui.inspect")
        return f"window {i['window'][0]:.0f}x{i['window'][1]:.0f} pt, zoom {i['zoom']}, settings rule: {i['settings']['rule']}"

    report.info("ui.inspect", window_scale())

    # --- shutdown --------------------------------------------------------------------------
    def clean_exit():
        c.call("engine.execute", command="file.new", params={})
        c.settle()
        need(keyfile.exists(), "key file missing while running")
        c.call("engine.execute", command="ui.quit", params={})
        try:
            proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            raise AssertionError("ui.quit did not close the app within 15 s")
        time.sleep(0.3)
        need(not keyfile.exists(), "control-key file left behind after exit")
        return f"ui.quit: exit code {proc.returncode}; key file removed"

    report.check("ui.quit exits and removes the control key", clean_exit)


def diff(a, b):
    if len(a) != len(b):
        return f"{len(a)} -> {len(b)} paragraphs"
    for x, y in zip(a, b):
        if x != y:
            return f"{x!r} -> {y!r}"
    return "equal"


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", help="path to the scriptcraft binary (default: target/<profile>/scriptcraft)")
    ap.add_argument("--profile", default="debug", choices=["debug", "release"])
    ap.add_argument("--strict", action="store_true", help="count reproduced known anomalies (ANOM) as failures")
    ap.add_argument("--port", type=int, default=7991)
    ap.add_argument("--out", help="directory for screenshots and results.json")
    sys.exit(run(ap.parse_args()))

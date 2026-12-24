"""Uses the package on bindings/page without a person and without a window: python3 check.py. Its exit code is 0 or 1."""

import concurrent.futures
import contextlib
import ctypes
import gc
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import warnings
import zlib
from dataclasses import dataclass
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
SITE = HERE.parent / "page"
OWN = HERE.parent / "examples"
sys.path[:0] = [str(HERE), str(HERE / "examples")]

import lilyframe
from lilyframe import Action, Error, EventKind, Mod, Page, Pointer, Script, Status, View

COMMAND = Mod.SUPER if sys.platform == "darwin" else Mod.CONTROL
BUTTON = (0x2F, 0x6F, 0xDE)
# (A busy machine is slow, not wrong.)
PATIENCE = 60

done, failed = 0, 0


def check(right, what):
    global done, failed
    done += 1
    if not right:
        failed += 1
        print(f"  line {sys._getframe(1).f_lineno}: {what}")


@contextlib.contextmanager
def refused(status, what):
    try:
        yield
    except Error as error:
        check(error.status == status and str(error), f"{what}: {error.status}, {error}")
    else:
        check(False, f"{what} is not refused")


def heard(view, kind, right=lambda event: True):
    """The next event of this kind that is right, or None after a time."""
    until = time.monotonic() + PATIENCE
    while time.monotonic() < until:
        for event in view.events():
            if event.kind == kind and right(event):
                return event
        with contextlib.suppress(Error):
            view.wait(0.05)
    return None


def told(view, message):
    return heard(view, EventKind.MESSAGE, lambda event: event.json() == message) is not None


def click(view, x, y):
    for kind in (Pointer.MOVE, Pointer.DOWN, Pointer.UP):
        view.pointer(kind, x, y)


def colour(picture, x, y):
    at = round(y * picture.scale) * picture.stride + round(x * picture.scale) * 4
    return tuple(picture.pixels[at : at + 4])


def page_used(threaded):
    print("the page used" + (", on a thread of the library's" if threaded else ""))
    wakes = []

    def wake():
        wakes.append(threading.get_ident())
        raise RuntimeError("a wake that fails")

    lost, sys.unraisablehook = sys.unraisablehook, lambda _: None
    with View(480, 400, threaded=threaded, wake=wake) as view:
        check(view.picture is None and view.refresh() == [], "a view without a page has no picture")
        view.load_folder(SITE)
        view.post({"host": "Python"})
        view.wait(PATIENCE)
        check(wakes, "the program is woken, and what its wake raises stays out of the library")
        check(told(view, {"kind": "ready"}), "the page says it is ready")
        check(view.refresh() == [(0, 0, 480, 400)], "the first picture is new as a whole")
        picture = view.picture
        check(picture[1:] == (480, 400, 480 * 4, 1.0) and len(picture.pixels) == 480 * 400 * 4, f"its size: {picture[1:]}")
        check(colour(picture, 56, 140) == (*BUTTON, 255), f"the button's colour: {colour(picture, 56, 140)}")
        check(view.refresh() == [], "the same picture is not told twice")

        click(view, 100, 130)
        check(told(view, {"kind": "count", "count": 1}), "the button answers a click")
        view.wait(PATIENCE)
        changed = view.refresh()
        check(changed and view.picture.pixels.obj is picture.pixels.obj, "the picture changed, at the same place in memory")
        x, y, width, height = part = changed[0]
        rows = [picture.pixels[row * picture.stride :][x * 4 : (x + width) * 4] for row in range(y, y + height)]
        check(picture.part(part) == b"".join(rows), "a part of the picture is its rows")
        parts = bytes(picture.pixels)
        view._since = 0
        view.refresh()
        check(bytes(view.picture.pixels) == parts, "the parts that changed are all that changed")

        click(view, 200, 180)
        caret = heard(view, EventKind.CARET, lambda event: event.value == 1)
        check(caret and caret.height > 0, f"the caret's place: {caret}")
        view.key(Action.DOWN, "KeyZ", "Z", Mod.SHIFT)
        view.key(Action.UP, "KeyZ")
        view.text("oé")
        check(told(view, {"kind": "name", "name": "Zoé"}), "a key and a text are typed")
        view.key(Action.DOWN, "Backspace", "\x7f")
        view.compose("にほ", 1)
        view.compose("日本")
        view.text("日本")
        check(told(view, {"kind": "name", "name": "Zo日本"}), "a composition ends in its text")
        for letter in "ac":
            view.key(Action.DOWN, letter, letter, COMMAND)
        copied = heard(view, EventKind.CLIPBOARD)
        check(copied and copied.text == "Zo日本", f"the copied text: {copied}")
        view.clipboard("Ada\n")
        view.key(Action.DOWN, "KeyV", "v", COMMAND)
        check(told(view, {"kind": "name", "name": "Ada"}), "a paste takes the text given")

        view.wheel(200, 300, 0, 1)
        view.wheel(200, 300, 0, -20, pixels=True)
        view.color_scheme(True)
        view.visible(False)
        view.focus(False)
        view.visible(True)
        view.pointer(Pointer.LEAVE)
        view.resize(500, 420, 2)
        view.wait(PATIENCE)
        check(view.refresh() == [(0, 0, 1000, 840)], "a picture of a new size is new as a whole")
        check(view.picture[1:] == (1000, 840, 4000, 2.0), f"the new size: {view.picture[1:]}")
        view.wheel(20, 20, 0, -100)
        view.wait(PATIENCE)
        view.refresh()
        check(colour(view.picture, 56, 140) == (*BUTTON, 255), f"the button's colour at scale 2: {colour(view.picture, 56, 140)}")
        check(view.alpha_at(56, 140) == 255 and view.alpha_at(-5, 0) == 0, "its opacity")
        with contextlib.suppress(ImportError):
            import numpy

            pixels = numpy.frombuffer(view.picture.pixels, "u1").reshape(840, 1000, 4)
            check(tuple(pixels[280, 112]) == (*BUTTON, 255) and pixels.flags.writeable, "numpy shares the picture")
        view.resize(100, 50)
        view.wait(PATIENCE)
        view.refresh()
        check(view.picture[1:] == (100, 50, 400, 1.0) and len(view.picture.pixels) == 20000, "a smaller picture")
        with refused(Status.UNSUPPORTED, "an update of a page on its own thread") if threaded else contextlib.nullcontext():
            seconds = view.update()
            check(seconds is None or seconds >= 0, f"the next turn: {seconds}")
    sys.unraisablehook = lost


MENU = """<!doctype html><style>:root{--accent:#f00} b{color:var(--accent)} button{position:absolute;left:0;top:60px}</style>
<b data-value="health"></b><i data-show="alive">alive</i><button data-call="use" data-with='["Sword"]'>Use</button>
<script>
lilyframe.values.level = 3;
lilyframe.provide({
    heal(amount) { return lilyframe.values.health += amount; },
    async cost(item) { return (await lilyframe.app.price(item)).gold; },
    fail() { throw new Error("no luck"); },
});
</script>"""


def bound_page(threaded):
    print("an HTML page bound to the program" + (", on a thread of the library's" if threaded else ""))
    with Page.from_sources({"menu.html": MENU}, 300, 200, threaded=threaded) as page:
        healths, used = [], []
        page.on_change("health", healths.append)
        page.set("health", 10)
        check(page.call("heal", 5) == 15 and page.get("health") == 15, "a function of the page's, and the value it changed")
        page.wait(PATIENCE)
        check(healths == [15], f"the change is told, the program's own is not: {healths}")
        check(page.get("level") == 3, "a value the page gave")
        page.define("price", lambda item: {"gold": len(item)})
        check(page.call("cost", "Sword") == 5, "a function of the program's")
        pool = concurrent.futures.ThreadPoolExecutor(1)
        page.define("price", lambda item: pool.submit(lambda: {"gold": 7}))
        check(page.call("cost", "Sword") == 7, "one that answers later")
        page.define("price", {}.__getitem__)
        lost, sys.stderr = sys.stderr, open(os.devnull, "w")
        try:
            page.call("cost", "Sword")
            check(False, "a function that fails is not told")
        except Error as error:
            check(error.status == Status.CALL_FAILED and "KeyError" in str(error), f"a function that fails, told to the page: {error}")
        finally:
            sys.stderr.close()
            sys.stderr = lost
        with refused(Status.CALL_FAILED, "a function of the page's that throws"):
            page.call("fail")
        page.define("use", used.append)
        click(page, 10, 70)
        page.wait(PATIENCE)
        check(used == ["Sword"], f"an attribute calls the program: {used}")
        page.refresh()
        before = bytes(page.picture.pixels)
        page.set_style("--accent", "#00f")
        page.set("alive", True)
        page.wait(PATIENCE)
        page.refresh()
        check(before != bytes(page.picture.pixels), "a style and a value that is shown change the picture")
        check(page.describe() is None, "it has no types")


def shared_menu():
    """The menu every adapter shows, used by a person: ../examples/menu.html."""
    print("the shared menu, in HTML")
    said = []
    with Page.open(OWN / "menu.html", 300, 260) as menu:
        menu.define("save", lambda: said.append("save"))
        menu.on_change("volume", said.append)
        menu.on_change("name", said.append)
        menu.set("name", "Zo")
        menu.set("volume", 10)
        menu.wait(PATIENCE)
        click(menu, 189, 118)  # "-"
        click(menu, 160, 74)
        menu.text("é")
        menu.wait(PATIENCE)
        check(said == [0, "Zoé"] and menu.get("muted") is True, f"its button and its field change its values: {said}")
        click(menu, 249, 191)  # "Save", one line lower: "The sound is off." is shown
        menu.wait(PATIENCE)
        check(said[2:] == ["save"], f"its button calls the program: {said[2:]}")
        check(menu.call("change", 30) == 30 and menu.get("volume") == 30, "its function is called")


def examples():
    """The examples without a window, run as their README says, on copies of the shared pages."""
    print("the examples")
    here = Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        shutil.copytree(OWN, folder / "examples", ignore=shutil.ignore_patterns(".lily", "hud.html"))
        shutil.copytree(here / "examples", folder / "python" / "examples")
        for name, words in {"bag.py": ["the player uses: Sword", "heal gives 75 and health is 75"], "rules.py": ["level 3 strikes:"]}.items():
            run = subprocess.run(
                [sys.executable, folder / "python" / "examples" / name],
                cwd=folder, env={**os.environ, "PYTHONPATH": str(here)}, capture_output=True, text=True, timeout=PATIENCE * 4,
            )
            check(run.returncode == 0 and all(w in run.stdout for w in words), f"{name}: {run.stdout}{run.stderr}")
        picture = folder / "bag.png"
        check(picture.is_file() and picture.read_bytes()[16:24] == (584).to_bytes(4, "big") + (340).to_bytes(4, "big"), "bag.py's picture")


@dataclass
class Item:
    name: str
    count: int
    rank: str = "common"


def says(error, *words):
    return all(word in str(error) for word in words)


def froglet():
    frog = os.environ.get("LILYFRAME_FROG") or shutil.which("frog")
    if frog is None:
        return print("the pages and scripts in Froglet: not checked, there is no frog here ($LILYFRAME_FROG, or on the PATH)")
    print(f"the pages and scripts in Froglet, with {frog}")
    with tempfile.TemporaryDirectory() as folder:
        for name in ("hud.fletx", "hud.moss", "rules.flet"):
            shutil.copy(OWN / name, folder)
        froglet_page(Path(folder))
        froglet_swept(Path(folder))
        froglet_script(Path(folder))
        froglet_saved(Path(folder))
    examples()


def froglet_page(folder):
    changed, used = [], []
    with Page.open(folder / "hud.fletx", 300, 260, transparent=True) as hud:
        check(hud.get("health") == 100 and hud.get("items") == [], "its values as it starts")
        hud.define("price", {"Sword": 250, "Potion": 12}.__getitem__)
        hud.define("use", used.append)
        hud.on_change("health", changed.append)
        hud.set("health", 25)
        hud.set("items", [Item("Sword", 1, "epic"), {"name": "Potion", "count": 5, "rank": "common"}])
        hud.wait(PATIENCE)
        hud.refresh()
        check(colour(hud.picture, 20, 49) == (0xF5, 0xA5, 0x24, 255), f"the bar is low: {colour(hud.picture, 20, 49)}")
        hud.set_style("color.low", "#00ff00")
        hud.wait(PATIENCE)
        hud.refresh()
        check(colour(hud.picture, 20, 49) == (0, 255, 0, 255), "a MOSS token set by the program")
        check(hud.call("heal", 50) == 75 and hud.get("health") == 75, "a function of the page's")
        hud.wait(PATIENCE)
        check(changed == [75], f"the page's change is told: {changed}")
        click(hud, 40, 90)
        hud.wait(PATIENCE)
        check(used == ["Sword"], f"the page calls the program: {used}")
        about = hud.describe()
        check([value["type"] for value in about["values"]] == ["Int", "List<Item>"], "it says its types")
        for call, words in (
            (lambda: hud.set("helth", 1), ("helth", "health?")),
            (lambda: hud.set("health", "x"), ("health", "Int", '"x"')),
            (lambda: hud.set("items", [Item("Sword", 1), {"name": "Potion"}]), ("items[1]", "count")),
            (lambda: hud.set("items", [Item("Sword", 1, "gold")]), ("items[0].rank", "gold")),
            (lambda: hud.call("heal"), ("heal(amount: Int)",)),
            (lambda: hud.call("hel", 1), ("hel", "heal?")),
            (lambda: hud.set_style("color.lo", "red"), ("color.lo", "color.low")),
        ):
            try:
                call()
                check(False, f"not refused: {words}")
            except Error as error:
                check(says(error, *words), f"a mistake is named: {error}")


def froglet_swept(folder):
    """What frog wrote beside the page was swept away, not its own folder: the page is built again."""
    (folder / "hud.html").unlink()
    with Page.open(folder / "hud.fletx", 300, 260) as hud:
        check(hud.get("health") == 100 and (folder / "hud.html").exists(), "a page whose built file is gone is built again")


def froglet_script(folder):
    with Script.open(folder / "rules.flet") as rules:
        rules.define("random", lambda most: 1)
        check(rules.call("strike", 10, 3) == {"damage": 7, "critical": False}, "a script's function")
        check(rules.call("strike", 10) == {"damage": 10, "critical": False}, "an argument that has a default")
        rules.define("random", lambda most: 0)
        rules.set("level", 2)
        check(rules.call("strike", 10, 3) == {"damage": 34, "critical": True}, "with the program's value and function")
        check(rules.call("levelUp") == 3 and rules.get("level") == 3, "and the script's")
        said = [event.text for event in rules.events() if event.kind == EventKind.CONSOLE]
        check(said == ["level 3"], f"what it prints: {said}")
    broken = folder / "broken.flet"
    broken.write_text("export fun half(of: Int): Int {\n    return off / 2;\n}\n")
    try:
        Script.open(broken).close()
        check(False, "a script that does not compile")
    except Error as error:
        check(says(error, "broken.flet:2:12", "off"), f"a mistake has its file, line and column: {error}")
    broken.write_text("export fun half(of: Int): Int {\n    if (of < 0) { throw Error(\"Half\", \"below zero\"); }\n    return of / 2;\n}\n")
    with Script.open(broken) as script:
        try:
            script.call("half", -1)
            check(False, "a script that throws")
        except Error as error:
            check(says(error, "broken.flet", "2", "below zero"), f"so has one while it runs: {error}")
        check(script.call("half", 4) == 2, "and it goes on")
    # (An endless loop is ended the same way after 100,000,000 turns: some seven seconds, not spent here.)
    broken.write_text("export fun swell(): Int {\n    var text = \"0123456789abcdef\";\n    while (true) { text = \"${text}${text}\"; }\n"
                      "    return text.length;\n}\nexport fun fine(): Int { return 7; }\n")
    with Script.open(broken) as script:
        try:
            script.call("swell")
            check(False, "a script that takes all the memory there is")
        except Error as error:
            check(says(error, "broken.flet:3", "FLET5007"), f"what would take all the memory is ended, with its line: {error}")
        check(script.call("fine") == 7, "and the next call is answered")


def froglet_saved(folder):
    lost, sys.stderr = sys.stderr, open(folder / "said.txt", "w")
    try:
        with Page.open(folder / "hud.fletx", 300, 260, watch=True) as hud:
            hud.set("health", 25)
            hud.wait(PATIENCE)
            hud.events()
            styles, page = folder / "hud.moss", folder / "hud.fletx"
            styles.write_text(styles.read_text().replace("#f5a524", "#0000ff"))
            check(heard(hud, EventKind.LOADED), "a saved style reloads the page")
            hud.wait(PATIENCE)
            hud.refresh()
            check(colour(hud.picture, 20, 49) == (0, 0, 255, 255) and hud.get("health") == 25, "with its values")
            good = page.read_text()
            page.write_text(good.replace("{health()}", "{helth()}", 1))
            told = heard(hud, EventKind.DIAGNOSTIC)
            check(told and told.json()["file"].endswith("hud.fletx") and told.json()["line"] > 1, f"a mistake is told: {told}")
            check(hud.call("heal", 1) == 26, "and the page goes on")
            page.write_text(good)
            check(heard(hud, EventKind.LOADED), "until it is mended")
    finally:
        sys.stderr.close()
        sys.stderr = lost
    check("hud.fletx:" in (folder / "said.txt").read_text(), "the mistake is in the terminal too")


def errors():
    print("errors")
    with refused(Status.ALREADY_SET, "init after a view"):
        lilyframe.init()
    try:
        lilyframe._library_file("/no/such/library")
    except FileNotFoundError as error:
        check("/no/such/library" in str(error), f"the places looked in: {error}")
    with refused(Status.INVALID_ARGUMENT, "a view without a size"):
        View(0, 100)

    view = View(100, 100)
    view.load_folder("/no/such/folder")
    with refused(Status.LOAD_FAILED, "a folder that does not exist"):
        view.wait(PATIENCE)
    event = heard(view, EventKind.LOAD_FAILED)
    check(event and event.text, "why the page is not loaded")
    with refused(Status.INVALID_ARGUMENT, "a modifier that does not exist"):
        view.pointer(Pointer.MOVE, 1, 1, mods=0x400)
    for wrong in (lambda: view.load_folder(SITE, "a.html\0.txt"), lambda: view.post(float("nan")), lambda: view.pointer(1, "x")):
        try:
            wrong()
            check(False, "a wrong argument is not refused")
        except (ValueError, Error, ctypes.ArgumentError):
            check(True, "")
    view.load_html("<script>lilyframe.postMessage('é'.repeat(5000))</script>")
    check(told(view, "é" * 5000), "a long message comes whole")

    # A page belongs to the thread that runs it.
    refusals = []

    def elsewhere():
        for call in (view.update, view.close):
            try:
                call()
            except Error as error:
                refusals.append(error.status)

    thread = threading.Thread(target=elsewhere)
    thread.start()
    thread.join()
    check(refusals == [Status.WRONG_THREAD] * 2, f"another thread is refused: {refusals}")

    view.close()
    view.close()
    for call in (view.update, view.refresh, view.events, lambda: view.text("a"), lambda: view.load_html("a")):
        with refused(Status.INVALID_VIEW, "a call on a closed view"):
            call()

    with warnings.catch_warnings(record=True) as warned:
        warnings.simplefilter("always")
        forgotten = View(10, 10, threaded=True)
        number = forgotten._handle
        del forgotten
        gc.collect()
    check([w.category for w in warned] == [ResourceWarning], "a view that is forgotten is told")
    check(lilyframe._library().lfe_view_focus(number, 1) == Status.INVALID_VIEW, "and closed")


def command():
    print("the command")
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder, "page.png")
        line = [sys.executable, "-m", "lilyframe", str(SITE / "index.html"), "--size=480x400", "--scale=2", f"--out={out}"]
        ran = subprocess.run(line, cwd=HERE, capture_output=True, text=True)
        check(ran.returncode == 0, ran.stderr)
        file = out.read_bytes()
        length = struct.unpack(">I", file[33:37])[0]
        rows = zlib.decompress(file[41 : 41 + length])
        at = 280 * (1 + 960 * 4) + 1 + 112 * 4
        check(struct.unpack(">II", file[16:24]) == (960, 800) and len(rows) == 800 * (1 + 960 * 4), "the PNG file's size")
        check(tuple(rows[at : at + 4]) == (*BUTTON, 255), "the button's colour in it")
        line[3] = str(SITE / "none.html")
        ran = subprocess.run(line, cwd=HERE, capture_output=True, text=True)
        check(ran.returncode == 1 and "none.html" in ran.stderr, f"a page that is not there: {ran.stderr}")
        check("Traceback" not in ran.stderr, "is an error told in a line")


def stay_behind():
    """Keeps Tk, on a Mac, from the Dock and from taking the keyboard: it makes itself the active application as it starts."""
    objc = ctypes.CDLL("/usr/lib/libobjc.dylib")
    frameworks = "/System/Library/Frameworks"
    services = ctypes.CDLL(f"{frameworks}/ApplicationServices.framework/ApplicationServices")
    ctypes.CDLL(f"{frameworks}/AppKit.framework/AppKit")
    this_process, agent = (ctypes.c_uint32 * 2)(0, 2), 4
    services.TransformProcessType(this_process, agent)
    kind = ctypes.CFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_long)
    nothing = kind(lambda _self, _name, _value: True)
    objc.objc_getClass.restype = objc.sel_registerName.restype = ctypes.c_void_p
    objc.class_replaceMethod.argtypes = [ctypes.c_void_p, ctypes.c_void_p, kind, ctypes.c_char_p]
    for name in (b"activateIgnoringOtherApps:", b"setActivationPolicy:"):
        objc.class_replaceMethod(objc.objc_getClass(b"NSApplication"), objc.sel_registerName(name), nothing, b"c@:q")
    return nothing


def sharp_widget(root, until):
    """A Mac's own layer over the widget, in a window that is far outside the screen."""
    import tkinter
    from tkinter import ttk

    import lilyframe.tk

    window = tkinter.Toplevel(root)
    window.overrideredirect(True)
    window.geometry("400x300+-4000+100")
    tabs = ttk.Notebook(window)
    first, second = tkinter.Frame(tabs), tkinter.Frame(tabs)
    tabs.add(first, text="one")
    tabs.add(second, text="two")
    tabs.pack(fill="both", expand=True)
    clip = tkinter.Frame(first, width=200, height=100)
    clip.place(x=10, y=20)
    page = lilyframe.tk.Page(clip, width=300, height=80)
    page.place(x=0, y=0)
    page.view.load_html("<body style='margin:0;background:#123456'><p>under a clip")
    plain = lilyframe.tk.Page(first, width=50, height=40, sharp=False)
    plain.place(x=10, y=140)
    plain.view.load_html("<body style='background:#123456'>")
    until(lambda: page._layer is not None and page._layer.frame is not None, "the page has a layer of its window")
    layer = page._layer
    size = (round(300 * layer.density), round(80 * layer.density))
    until(lambda: (layer.frame.width, layer.frame.height) == size, f"its picture has the screen's pixels: {size}")
    surfaces = ctypes.CDLL("/System/Library/Frameworks/IOSurface.framework/IOSurface")
    surfaces.IOSurfaceGetBaseAddress.restype, surfaces.IOSurfaceGetBaseAddress.argtypes = ctypes.c_void_p, [ctypes.c_void_p]

    def corner():
        # (Its last row: BGRA.)
        start = surfaces.IOSurfaceGetBaseAddress(layer.frame.surface) + (layer.frame.height - 1) * layer.frame.stride
        return ctypes.string_at(start, 4) == bytes((0x56, 0x34, 0x12, 0xFF))

    until(corner, "and the page's colour")

    def shown():
        return layer._placed[0]

    left, above = clip.winfo_rootx() - window.winfo_rootx(), clip.winfo_rooty() - window.winfo_rooty()
    until(lambda: layer._placed[4:8] == (left, above, left + 200, above + 80), "no more of it than its frame lets one see")
    clip.place(x=30, y=20)
    until(lambda: layer._placed[4] == left + 20, "it follows a frame around it that moves")
    tabs.select(second)
    until(lambda: not shown(), "it goes with its tab")
    tabs.select(first)
    until(shown, "and comes back with it")
    page.place(x=0, y=150)
    until(lambda: not shown(), "nothing of it is seen outside its frame")
    until(lambda: plain._image.width() == 50 and plain._layer is None, "sharp=False: Tk draws the page")
    window.destroy()
    check(layer._layer is None and not layer._held and page.view.closed, "the layer and its pictures end with the window")
    layer.close()


def widget():
    try:
        import tkinter
    except ImportError:
        return print("the tkinter widget: not checked, this Python has no tkinter")
    if tkinter.TkVersion < 8.6:
        return print(f"the tkinter widget: not checked, Tk {tkinter.TkVersion} is too old")
    print("the tkinter widget, in a window that is never shown")
    kept = stay_behind() if sys.platform == "darwin" else None
    import lilyframe.tk
    import window

    root = tkinter.Tk()
    root.withdraw()
    said = []
    window.said = said.append
    page = window.show(root)
    # The user's own clipboard is left alone.
    clipboard = ["Ada"]
    page.clipboard_get = lambda: clipboard[-1]
    page.clipboard_clear = lambda: None
    page.clipboard_append = clipboard.append
    root.update()
    page.winfo_id()  # (A window that is not shown gets no event before something asks for it.)

    def until(right, what):
        end = time.monotonic() + PATIENCE
        while not right() and time.monotonic() < end:
            root.update()
            time.sleep(0.005)
        check(right(), what)

    def message(value):
        return lambda: any(event.kind == EventKind.MESSAGE and event.json() == value for event in said)

    def key(handler, keysym, char="", state=0):
        # (Tk gives keys to the window that has the keyboard alone.)
        handler(SimpleNamespace(keysym=keysym, char=char, state=state, keycode=0xFF << 24 if sys.platform == "darwin" else 0))

    until(message({"kind": "ready"}), "the page says it is ready")
    until(lambda: page._image.width() == 480 and page._image.get(56, 140) == BUTTON, "the button's colour in Tk's image")
    page.event_generate("<Motion>", x=56, y=140)
    hand = "pointinghand" if sys.platform == "darwin" else "hand2"
    until(lambda: str(page.cget("cursor")) == hand, "the pointer's look over a button")
    page.event_generate("<ButtonPress>", button=1, x=100, y=130)
    page.event_generate("<ButtonRelease>", button=1, x=100, y=130)
    until(message({"kind": "count", "count": 1}), "the button answers a click")
    page.event_generate("<ButtonPress>", button=1, x=200, y=180)
    page.event_generate("<ButtonRelease>", button=1, x=200, y=180)
    until(lambda: any(event.kind == EventKind.CARET and event.value for event in said), "the caret's place")
    if sys.platform == "darwin":
        place = lilyframe.tk._place(SimpleNamespace(keysym="a", keycode=12 << 24 | ord("a")))
        check(place == "KeyQ", f"a key by its place, on a French keyboard: {place}")
    key(page._key_down, "Z", "Z", 1)
    key(page._key_up, "Z", "Z", 1)
    key(page._key_down, "o", "o")
    key(page._key_down, "??", "é")
    until(message({"kind": "name", "name": "Zoé"}), "typing")
    key(page._key_down, "BackSpace", "\x7f")
    until(message({"kind": "name", "name": "Zo"}), "a key without a text")
    if sys.platform == "darwin":
        page.event_generate("<<TkStartIMEMarkedText>>")
        key(page._key_down, "??", "に")
        page.event_generate("<<TkEndIMEMarkedText>>")
        page.event_generate("<<TkClearIMEMarkedText>>")
        key(page._key_down, "??", "日")
        until(message({"kind": "name", "name": "Zo日"}), "a composition ends in its text")
    key(page._key_down, "a", "a", 8 if sys.platform == "darwin" else 4)
    page.event_generate("<<Copy>>")
    until(lambda: len(clipboard) == 2, "a copy is given to the clipboard")
    clipboard.append("Ada")
    page.event_generate("<<Paste>>")
    until(message({"kind": "name", "name": "Ada"}), "a paste")

    before = bytes(page.view.picture.pixels)
    page.event_generate("<MouseWheel>", x=200, y=300, delta=-3 if sys.platform == "darwin" else -120)
    until(lambda: bytes(page.view.picture.pixels) != before, "the wheel scrolls")
    root.geometry("300x200")
    until(lambda: page._image.width() == 300 and page._image.height() == 200, "the page is as large as its widget")
    for name in lilyframe.tk._CURSORS.values():
        page.configure(cursor=name)
    if sys.platform == "darwin":
        sharp_widget(root, until)

    # A page that says something ends its own widget: nothing of it runs after that.
    faults = []
    root.report_callback_exception = lambda *fault: faults.append(fault)
    root.tk.createcommand("bgerror", faults.append)
    page._on_event = lambda event: event.kind == EventKind.MESSAGE and page.destroy()
    page.view.load_html("<script>lilyframe.postMessage(1)</script>")
    until(lambda: page.view.closed, "the view ends with its widget")
    until(lambda: root.after(200, root.quit) and not root.mainloop(), "Tk's loop goes on")
    check(not faults, f"nothing is called after the end: {faults}")
    with refused(Status.INVALID_VIEW, "a view whose widget is gone"):
        page.view.update()
    root.destroy()
    del kept


if __name__ == "__main__":
    print(f"Python {sys.version.split()[0]}, {lilyframe._library_file(None)}")
    page_used(False)
    page_used(True)
    bound_page(False)
    bound_page(True)
    shared_menu()
    froglet()
    errors()
    command()
    widget()
    print(f"{done} checks, {failed} failed")
    sys.exit(failed != 0)

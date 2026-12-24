// The two sides of the seam, line by line. A line of the program stands at the row of the line of the page it is tied to.
// The program's lines are those of LilyFrame's repository (bindings/<language>/README.md, main at 6908e4bb), with the names of this page.
import { paint } from '../../code.js'

const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), c = (k, s) => `<span class="c-${k}">${s}</span>`
// What the shared painter does not know: Avalonia's markup, whose attributes stay whole when a line is broken, and the two words of Swift it has not met.
const xml = s => safe(s).replace(/(&lt;\/?)([\w:]+)|(\/?>)|([\w:.]+)=("[^"]*")/g, (m, open, tag, end, name, text) => tag ? c('pu', open) + c('tg', tag) : end ? c('pu', end) : `<span class="embed-whole">${c('at', name)}=${c('st', text)}</span>`)
const swift = s => paint(s, 'js').replace(/\btry\b/g, c('kw', 'try')).replace(/\b(Int|Bool)\b/g, c('ty', '$1'))
export const colours = (s, language) => language === 'axaml' ? /^\s*</.test(s) ? xml(s) : paint(s, 'cs') : language === 'swift' ? swift(s) : paint(s, language)

// ---- the page's two files. `ties` names the rows where the two sides answer each other; `open` is the program's alone, and opens the whole file; `other`: the row is of another file.
export const PAGES = {
  lamp: {
    file: 'lamp.fletx', ties: { 2: 'open', 3: 'room', 4: 'light', 6: 'turn', 8: 'dim', 12: 'style' },
    lines: ['include std.dom', 'include "lamp.moss" as s', 'store {', '    room: String = ""', '    light: Int = 100', '}', 'extern "app" fun turn(on: Bool)', '',
      'export fun dim(by: Int): Int {', '    setLight(max(0, light() - by))', '    return light()', '}', 'tokens { color.lamp: #FFC24D }'], other: { 12: 'lamp.moss' },
  },
  rules: {
    file: 'evening.flet', ties: { 2: 'open', 6: 'someone', 8: 'level' },
    lines: ['// The rules of the evening lights. They have no page:', '// the program reads them and calls level.', 'store var dusk: Int = 18', 'store var night: Int = 23', 'store var low: Int = 20', '', 'extern "app" fun someone(room: String): Bool', '',
      'export fun level(room: String, hour: Int): Int {', '    if (hour < dusk) { return 0 }', '    if (hour >= night || !someone(room)) { return low }', '    return 100', '}'],
  },
}

// ---- the programs. `host` is the drawing of the program around the page (hosts.js). In a line, 73, 10, 21, "Salon" and "#F78BB6" stand for what the program holds now, and in C the lengths 4, 5 and 13 follow;
// `beside`: the line names a value without showing it, so it is written after it; `answer`: the row where a call's answer comes, when it is not the call's; `script`: the file of the rules' lines, when it is not `file`.
const row = (...given) => Object.assign(Array(13).fill(''), ...given)
export const PROGRAMS = [
  {
    name: 'Avalonia', paint: 'axaml', host: 'kit', kit: 'avalonia', file: 'MainWindow.axaml, .axaml.cs', script: 'MainWindow.axaml.cs',
    lamp: row({ 0: '<Window … xmlns:lf="using:LilyFrame.Embed">', 2: '  <lf:LilyFrameView Name="Lamp" Source="ui/lamp.fletx">', 3: '    <lf:Bind Name="room" Value="{Binding Room}" />', 4: '    <lf:Bind Name="light" Value="{Binding Light}" />', 6: '    <lf:Define Name="turn" Command="{Binding Turn}" />', 7: '  </lf:LilyFrameView>', 8: 'int left = Lamp.Page!.Call<int>("dim", 10);', 12: 'Lamp.Page!.SetStyle("color.lamp", "#F78BB6");' }),
    beside: ['room', 'light'],
    rules: row({ 0: 'using LilyFrame.Embed;', 2: 'using Script rules = Script.Open("ui/evening.flet");', 6: 'rules.Define("someone", (string room) => home.Has(room));', 8: 'int light = rules.Call<int>("level", "Salon", 21);' }),
  },
  {
    name: 'C#', paint: 'cs', host: 'kit', kit: 'cs', file: 'Program.cs',
    lamp: row({ 0: 'using LilyFrame.Embed;', 2: 'using Page lamp = Page.Open("ui/lamp.fletx");', 3: 'lamp.Set("room", "Salon");', 4: 'lamp.Set("light", 73);', 6: 'lamp.Define("turn", (bool on) => home.Turn(on));', 8: 'int left = lamp.Call<int>("dim", 10);', 12: 'lamp.SetStyle("color.lamp", "#F78BB6");' }),
    rules: row({ 0: 'using LilyFrame.Embed;', 2: 'using Script rules = Script.Open("ui/evening.flet");', 6: 'rules.Define("someone", (string room) => home.Has(room));', 8: 'int light = rules.Call<int>("level", "Salon", 21);' }),
  },
  {
    name: 'Swift', paint: 'swift', host: 'kit', kit: 'mac', file: 'Home.swift',
    lamp: row({ 0: 'import LilyFrameEmbed', 2: 'LilyFramePage(file: lamp) { page in', 3: '    try page.set("room", home.room)', 4: '    try page.set("light", home.light)', 5: '} bind: { page in', 6: '    try page.define("turn") { (on: Bool) in await home.turn(on) }', 7: '}', 8: 'let left: Int = try await page.call("dim", 10)', 12: 'try page.setStyle("color.lamp", "#F78BB6")' }),
    beside: ['room', 'light'],
    rules: row({ 0: 'import LilyFrameEmbed', 2: 'let rules = try Script(file: evening)', 6: 'try rules.define("someone") { (room: String) in home.has(room) }', 8: 'let light: Int = try rules.call("level", "Salon", 21)' }),
  },
  {
    name: 'Java', paint: 'java', host: 'kit', kit: 'swing', file: 'Lights.java',
    lamp: row({ 0: 'import lilyframe.*;', 1: 'var panel = new LilyFramePanel(Path.of("ui/lamp.fletx"), size);', 2: 'Page lamp = panel.page();', 3: 'lamp.set("room", "Salon");', 4: 'lamp.set("light", 73);', 6: 'lamp.define("turn", (Boolean on) -> home.turn(on));', 8: 'int left = lamp.call("dim", Integer.class, 10);', 12: 'lamp.setStyle("color.lamp", "#F78BB6");' }),
    rules: row({ 0: 'import lilyframe.*;', 2: 'Script rules = Script.open(Path.of("ui/evening.flet"));', 6: 'rules.define("someone", (String room) -> home.has(room));', 8: 'int light = rules.call("level", Integer.class, "Salon", 21);' }),
  },
  {
    name: 'Python', paint: 'python', host: 'kit', kit: 'tk', file: 'lights.py',
    lamp: row({ 0: 'import lilyframe.tk', 1: 'page = lilyframe.tk.Page(window, "ui/lamp.fletx")', 2: 'lamp = page.view', 3: 'lamp.set("room", "Salon")', 4: 'lamp.set("light", 73)', 6: 'lamp.define("turn", home.turn)', 8: 'left = lamp.call("dim", 10)', 12: 'lamp.set_style("color.lamp", "#F78BB6")' }),
    rules: row({ 0: 'import lilyframe', 2: 'rules = lilyframe.Script.open("ui/evening.flet")', 6: 'rules.define("someone", home.has)', 8: 'light = rules.call("level", "Salon", 21)' }),
  },
  {
    name: 'Rust', paint: 'rust', host: 'terminal', run: 'cargo run', picture: 'lamp.bmp', file: 'main.rs',
    lamp: row({ 0: 'use lilyframe_embed::{Page, ViewOptions};', 2: 'let lamp = Page::open("ui/lamp.fletx", ViewOptions::default())?;', 3: 'lamp.set("room", "Salon")?;', 4: 'lamp.set("light", 73)?;', 6: 'lamp.define("turn", move |on: bool| home.turn(on))?;', 8: 'let left: i64 = lamp.call("dim", 10)?;', 12: 'lamp.set_style("color.lamp", "#F78BB6")?;' }),
    rules: row({ 0: 'use lilyframe_embed::Script;', 2: 'let rules = Script::open("ui/evening.flet")?;', 6: 'rules.define("someone", move |room: String| home.has(&room))?;', 8: 'let light: i64 = rules.call("level", ("Salon", 21))?;' }),
  },
  {
    name: 'Node', paint: 'js', host: 'terminal', run: 'node --experimental-ffi lights.mjs', picture: 'lamp.png', file: 'lights.mjs',
    lamp: row({ 0: "import { Page } from './lilyframe.mjs';", 1: "using lamp = await Page.open('ui/lamp.fletx',", 2: '  { width: 640, height: 290 });', 3: "lamp.set('room', 'Salon');", 4: "lamp.set('light', 73);", 6: "lamp.define('turn', (on) => home.turn(on));", 8: "const left = await lamp.call('dim', 10);", 12: "lamp.setStyle('color.lamp', '#F78BB6');" }),
    rules: row({ 0: "import { Script } from './lilyframe.mjs';", 2: "const rules = await Script.open('ui/evening.flet');", 6: "rules.define('someone', (room) => home.has(room));", 8: "const light = await rules.call('level', 'Salon', 21);" }),
  },
  {
    name: 'C++', paint: 'c', host: 'bare', file: 'main.cpp',
    lamp: row({ 0: '#include "lilyframe.hpp"', 2: 'auto lamp = lilyframe::Page::open("ui/lamp.fletx");', 3: 'lamp.set("room", "Salon");', 4: 'lamp.set("light", 73);', 6: 'lamp.define("turn", [&](bool on) { home.turn(on); });', 8: 'int left = lamp.call<int>("dim", 10);', 12: 'lamp.set_style("color.lamp", "#F78BB6");' }),
    rules: row({ 0: '#include "lilyframe.hpp"', 2: 'auto rules = lilyframe::Script::open("ui/evening.flet");', 6: 'rules.define("someone", [&](std::string r) { return is_in(r); });', 8: 'int light = rules.call<int>("level", "Salon", 21);' }),
  },
  {
    name: 'C', paint: 'c', host: 'bare', file: 'main.c',
    lamp: row({ 0: '#include "lilyframe_embed.h"', 1: 'lfe_view_create(LFE_ABI_VERSION, &options, &lamp);', 2: 'lfe_view_open(lamp, "/path/to/ui/lamp.fletx");', 3: 'lfe_view_set_text(lamp, "room", "Salon", 5);', 4: 'lfe_view_set_int(lamp, "light", 73);', 6: 'lfe_view_define(lamp, "turn", turn, &home);', 8: 'lfe_view_call(lamp, "dim", "[10]", 4, &call);', 9: 'lfe_view_result(lamp, call, 1000, left, sizeof left, NULL);', 12: 'lfe_view_style(lamp, "color.lamp", "#F78BB6");' }),
    answer: 9,
    rules: row({ 0: '#include "lilyframe_embed.h"', 1: 'lfe_view_create(LFE_ABI_VERSION, &options, &rules);', 2: 'lfe_view_open(rules, "/path/to/ui/evening.flet");', 6: 'lfe_view_define(rules, "someone", someone, &home);', 8: 'lfe_view_call(rules, "level", "[\\"Salon\\", 21]", 13, &call);', 9: 'lfe_view_result(rules, call, 1000, light, sizeof light, NULL);' }),
  },
]

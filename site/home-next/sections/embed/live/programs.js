// The others: the lines of a program in its own language, beside those of the page it opens (app/<lang>/page.fletx). A line of the program stands
// at the row of the line of the page it is tied to. They are those of LilyFrame's repository (bindings/<language>/README.md, main at 6908e4bb), with the names of this page.
import { paint } from '../../../code.js'

const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), c = (k, s) => `<span class="c-${k}">${s}</span>`
// What the shared painter does not know: Avalonia's markup, and the words of Swift it has not met.
const xml = s => safe(s).replace(/([\w:.]+)=("[^"]*")|(&lt;\/?)([\w:]+)|\/?>/g, (m, name, text, open, tag) => name ? `<span class="embed-whole">${c('at', name)}=${c('st', text)}</span>` : tag ? c('pu', open) + c('tg', tag) : c('pu', m))
const swift = s => paint(s, 'js').replace(/\btry\b/g, c('kw', 'try')).replace(/\b(Int|Bool)\b/g, c('ty', '$1'))
const gd = s => paint(s, 'python').replace(/@onready/, c('kw', '@onready')).replace(/\bvar\b/, c('kw', 'var')).replace(/\$\w+/, m => c('ty', m))
export const colours = (s, language) => language === 'axaml' ? /^\s*</.test(s) ? xml(s) : paint(s, 'cs') : language === 'swift' ? swift(s) : language === 'gd' ? gd(s) : paint(s, language)

// ---- the page: its import, then the rows of page.fletx from its App on, and what each is to a program
export const TIES = { 1: 'open', 3: 'room', 4: 'light', 5: 'colour', 7: 'set', 9: 'dim' }
export const PAGE = ['import lamp.{Lamp, Light}', 'export fun App(): Node { return <Lamp light={here} set={set} /> }', 'store {', '    room: String = ""', '    light: Int = 100', '    colour: String = "#FFC24D"', '}', 'extern "app" fun set(level: Int)', '',
  'export fun dim(by: Int): Int {', '    setLight(max(0, light() - by))', '    return light()', '}']

// ---- the programs. `host`: the window around the page (hosts/<host>.js). In a line, 73, 10, "Salon" and "#F78BB6" stand for what the program holds now, and in C the lengths 4 and 5 follow;
// `beside`: the line names a value without showing it, so it is written after it; `answer`: the row where a call's answer comes, when it is not the call's.
// The first row is how the library comes into the program; the others are numbered from the page's App on (0).
const row = (library, given) => [library, ...Object.assign(Array(12).fill(''), given)]
// The engines come last (`engine`). `ready: false` keeps out of the page a program whose window is not finished.
export const PROGRAMS = [
  {
    name: 'C# and Avalonia', paint: 'axaml', host: 'avalonia', file: 'MainWindow.axaml, .axaml.cs', beside: ['room', 'light', 'colour'],
    lines: row('<Window xmlns:lf="using:LilyFrame.Embed">', { 0: '<lf:LilyFrameView Name="Lamp" Source="ui/page.fletx">', 2: '  <lf:Bind Name="room" Value="{Binding Room}" />', 3: '  <lf:Bind Name="light" Value="{Binding Light}" />', 4: '  <lf:Bind Name="colour" Value="{Binding Colour}" />', 6: '  <lf:Define Name="set" Command="{Binding Set}" />', 7: '</lf:LilyFrameView>', 8: 'int left = Lamp.Page!.Call<int>("dim", 10);' }),
  },
  {
    name: 'Swift', paint: 'swift', host: 'swiftui', file: 'Home.swift', beside: ['room', 'light', 'colour'],
    lines: row('import LilyFrameEmbed', { 0: 'LilyFramePage(file: lamp) { page in', 2: '    try page.set("room", home.room)', 3: '    try page.set("light", home.light)', 4: '    try page.set("colour", home.colour)', 5: '} bind: { page in home.page = page', 6: '    try page.define("set") { (n: Int) in await home.set(n) }', 7: '}', 8: 'let left: Int = try await home.page.call("dim", 10)' }),
  },
  {
    name: 'Java', paint: 'java', host: 'swing', file: 'Lights.java',
    lines: row('import lilyframe.*;', { 0: 'var panel = new LilyFramePanel(Path.of("ui/page.fletx"), size);', 1: 'Page lamp = panel.page();', 2: 'lamp.set("room", "Salon");', 3: 'lamp.set("light", 73);', 4: 'lamp.set("colour", "#F78BB6");', 6: 'lamp.define("set", (Integer level) -> home.set(level));', 8: 'int left = lamp.call("dim", Integer.class, 10);' }),
  },
  {
    name: 'Python', paint: 'python', host: 'tk', file: 'lights.py',
    lines: row('import lilyframe.tk', { 0: 'page = lilyframe.tk.Page(window, "ui/page.fletx")', 1: 'lamp = page.view', 2: 'lamp.set("room", "Salon")', 3: 'lamp.set("light", 73)', 4: 'lamp.set("colour", "#F78BB6")', 6: 'lamp.define("set", home.set)', 8: 'left = lamp.call("dim", 10)' }),
  },
  {
    name: 'Rust', paint: 'rust', host: 'terminal', run: 'cargo run', picture: 'lamp.bmp', file: 'main.rs',
    lines: row('use lilyframe_embed::{Page, ViewOptions};', { 0: 'let lamp = Page::open("ui/page.fletx", ViewOptions::default())?;', 2: 'lamp.set("room", "Salon")?;', 3: 'lamp.set("light", 73)?;', 4: 'lamp.set("colour", "#F78BB6")?;', 6: 'lamp.define("set", move |level: i64| home.set(level))?;', 8: 'let left: i64 = lamp.call("dim", 10)?;' }),
  },
  {
    name: 'Node', paint: 'js', host: 'terminal', run: 'node --experimental-ffi lights.mjs', picture: 'lamp.png', file: 'lights.mjs',
    lines: row("import { Page } from './lilyframe.mjs';", { 0: "using lamp = await Page.open('ui/page.fletx', size);", 2: "lamp.set('room', 'Salon');", 3: "lamp.set('light', 73);", 4: "lamp.set('colour', '#F78BB6');", 6: "lamp.define('set', (level) => home.set(level));", 8: "const left = await lamp.call('dim', 10);" }),
  },
  {
    name: 'C++', paint: 'c', host: 'bare', file: 'main.cpp',
    lines: row('#include "lilyframe.hpp"', { 0: 'auto lamp = lilyframe::Page::open("ui/page.fletx");', 2: 'lamp.set("room", "Salon");', 3: 'lamp.set("light", 73);', 4: 'lamp.set("colour", "#F78BB6");', 6: 'lamp.define("set", [&](int level) { home.set(level); });', 8: 'int left = lamp.call<int>("dim", 10);' }),
  },
  {
    name: 'C', paint: 'c', host: 'bare', file: 'main.c', answer: 10,
    lines: row('#include "lilyframe_embed.h"', { 0: 'lfe_view_open(lamp, "/path/to/ui/page.fletx");', 2: 'lfe_view_set_text(lamp, "room", "Salon", 5);', 3: 'lfe_view_set_int(lamp, "light", 73);', 4: 'lfe_view_set_text(lamp, "colour", "#F78BB6", 7);', 6: 'lfe_view_define(lamp, "set", set, &home);', 8: 'lfe_view_call(lamp, "dim", "[10]", 4, &call);', 9: 'lfe_view_result(lamp, call, 1000, left, size, NULL);' }),
  },
  {
    name: 'Godot', paint: 'gd', host: 'godot', file: 'lights.gd', engine: true, ready: true,
    lines: row('extends Node  # addons/lilyframe', { 0: '@onready var lamp = $Lamp', 2: 'lamp.SetValue("room", "Salon")', 3: 'lamp.SetValue("light", 73)', 4: 'lamp.SetValue("colour", "#F78BB6")', 6: 'lamp.Define("set", home.set_light)', 8: 'var left = lamp.CallFunction("dim", [10])' }),
  },
  {
    name: 'Unity', paint: 'cs', host: 'unity', file: 'Lights.cs', engine: true, ready: true,
    lines: row('using LilyFrame; using LilyFrame.Embed;', { 0: 'Page lamp = GetComponent<LilyFramePage>().Page;', 2: 'lamp.Set("room", "Salon");', 3: 'lamp.Set("light", 73);', 4: 'lamp.Set("colour", "#F78BB6");', 6: 'lamp.Define("set", (int level) => home.Set(level));', 8: 'int left = lamp.Call<int>("dim", 10);' }),
  },
  {
    name: 'Unreal Engine', paint: 'c', host: 'unreal', file: 'Lights.cpp', engine: true, ready: true,
    lines: row('#include "SLilyFrameView.h"', { 0: 'auto Lamp = FLilyFramePage::Open(TEXT("UI/page.fletx"));', 2: 'Lamp->SetText(TEXT("room"), TEXT("Salon"));', 3: 'Lamp->SetInt(TEXT("light"), 73);', 4: 'Lamp->SetText(TEXT("colour"), TEXT("#F78BB6"));', 6: 'Lamp->Define(TEXT("set"), SetLight);', 8: 'Lamp->Call(TEXT("dim"), LilyFrame::List(10), OnLeft);' }),
  },
].filter(program => program.ready !== false)

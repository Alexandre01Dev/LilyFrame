//! An installed app's window drawing its own title bar (Window Controls Overlay): `env(titlebar-area-*)` answered from
//! the title bar area the host gives (its width following the viewport's), their fallbacks without one; the desktop's
//! other environment variables; `app-region` on the boxes, carried in their records.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage, TitlebarArea};
use lilyframe_compiler::node::{Node, APP_REGION_DRAG, APP_REGION_NO_DRAG};
use lilyframe_compiler::ui::UiLength;

const PAGE: &str = "<!DOCTYPE html><html><head><style>\
    body { margin: 0 }\
    #bar { position: fixed; left: env(titlebar-area-x, 0); top: env(titlebar-area-y, 0); width: env(titlebar-area-width, 100%);\
           height: env(titlebar-area-height, 35px); -webkit-app-region: drag; }\
    #menu { app-region: no-drag; width: 50px; height: env( TITLEBAR-AREA-HEIGHT , 20px); }\
    #controls { width: calc(100vw - env(titlebar-area-width, 100vw) - env(titlebar-area-x, 0px)); height: 10px; }\
    #safe { padding-top: env(safe-area-inset-top, 9px); height: env(no-such-variable, 7px); width: var(--my-env(, 5px); }\
    #undefined { height: 12px; height: env(no-such-variable); }\
    </style></head><body><div id=bar><div id=menu></div></div><div id=controls></div><div id=safe></div><div id=undefined></div></body></html>";

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn px(length: UiLength) -> f64 {
    assert_eq!(length.unit, lilyframe_compiler::ui::UiLengthUnit::Points, "{length:?}");
    length.value
}

fn options(width: f64, area: Option<TitlebarArea>) -> CompileOptions {
    CompileOptions { viewport_width: width, viewport_height: 600.0, titlebar_area: area, best_effort: true, ..CompileOptions::default() }
}

#[test]
fn the_title_bar_areas_variables_are_the_overlays_and_their_fallbacks_without_one() {
    // A window 800 wide whose own buttons take 138 on the right, its title bar 33 tall (Windows's).
    let area = TitlebarArea { x: 0.0, y: 0.0, right: 138.0, height: 33.0 };
    let page = compile(PAGE, options(800.0, Some(area)));
    let bar = node(&page, "bar");
    assert_eq!((px(bar.style.width), px(bar.style.height)), (662.0, 33.0));
    assert_eq!(px(node(&page, "menu").style.height), 33.0);
    // VS Code's room for the window's buttons: 100vw - env(titlebar-area-width) - env(titlebar-area-x).
    assert_eq!(px(node(&page, "controls").style.width), 138.0);

    // No overlay (a browser's tab, a window with its system title bar): the fallbacks.
    let page = compile(PAGE, options(800.0, None));
    assert_eq!(px(node(&page, "bar").style.height), 35.0);
    assert_eq!(px(node(&page, "menu").style.height), 20.0);
    assert_eq!(px(node(&page, "controls").style.width), 0.0);
}

#[test]
fn a_desktops_other_environment_variables_and_an_undefined_one() {
    let page = compile(PAGE, options(800.0, None));
    let safe = node(&page, "safe");
    // safe-area-inset-top is 0px on a desktop (not the fallback); an unknown name takes its fallback; a custom
    // property whose name ends in "env(" is no env().
    assert_eq!(px(safe.style.padding.top), 0.0);
    assert_eq!(px(safe.style.height), 7.0);
    // Undefined without a fallback: invalid at computed-value time (unset: auto), the earlier 12px gone.
    assert_ne!(node(&page, "undefined").style.height.unit, lilyframe_compiler::ui::UiLengthUnit::Points);
}

#[test]
fn app_region_marks_the_boxes_a_press_drags_the_window_by_and_those_it_does_not() {
    let page = compile(PAGE, options(800.0, None));
    assert_eq!(node(&page, "bar").app_region, APP_REGION_DRAG);
    assert_eq!(node(&page, "menu").app_region, APP_REGION_NO_DRAG);
    // Not inherited, and none by default.
    assert_eq!(node(&page, "controls").app_region, 0);
    assert!(page.tree.nodes.iter().filter(|n| n.app_region != 0).count() == 2);
}

#[test]
fn a_resize_gives_the_title_bar_area_its_new_width() {
    let area = TitlebarArea { x: 0.0, y: 0.0, right: 138.0, height: 33.0 };
    let mut page = compile(PAGE, CompileOptions { states: true, ..options(800.0, Some(area)) });
    assert_eq!(px(node(&page, "bar").style.width), 662.0);
    let (changed, _) = page.resize(1200.0, 600.0);
    assert!(changed > 0);
    assert_eq!(px(node(&page, "bar").style.width), 1062.0);
    assert_eq!(px(node(&page, "controls").style.width), 138.0);
}

/// A value with many var() and no env() (or the other way round) is substituted in linear time: searched again for an
/// env( at each var(), 50 000 of them took seconds (the audit's M2).
#[test]
fn many_variables_are_substituted_in_linear_time() {
    let n = 50_000;
    let value: String = (0..n).map(|_| "var(--a)").collect::<Vec<_>>().join(" ");
    let page = format!(
        "<!DOCTYPE html><html><head><style>:root {{ --a: 1px }} #x {{ margin-left: {value}; width: calc(env(titlebar-area-width, 10px) + 0px); }}</style></head><body><div id=x></div></body></html>"
    );
    let started = std::time::Instant::now();
    let compiled = compile(&page, options(800.0, None));
    let took = started.elapsed();
    assert_eq!(px(node(&compiled, "x").style.width), 10.0);
    assert!(took < std::time::Duration::from_secs(2), "{took:?}");
}

/// The scalpel's title bar on Windows, its buttons on the right: env(titlebar-area-x) is 0, and its left padding
/// calc(0px - 6px). A math function is clamped to the range its property allows (CSS Values 4 §10.12): 0, where the
/// core refuses a negative padding, and the whole document with it (the window's first batch, status 4). A margin
/// takes a negative length: kept. Written as such, a negative padding drops the declaration.
#[test]
fn a_math_functions_negative_length_is_clamped_where_css_takes_none() {
    let page = "<!DOCTYPE html><html><head><style>body { margin: 0 }\
        #lit { padding-left: 3px; padding-left: -6px; }\
        #calc { padding-left: calc(0px - 6px); width: calc(10px - 20px); row-gap: max(-1px, -3px); margin-left: calc(1px - 5px); }\
        #scalpel { padding: 0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 calc(env(titlebar-area-x, 6px) - 6px); }\
        </style></head><body><div id=lit></div><div id=calc></div><div id=scalpel></div></body></html>";
    let area = TitlebarArea { x: 0.0, y: 0.0, right: 138.0, height: 33.0 };
    let page = compile(page, options(800.0, Some(area)));
    assert_eq!(px(node(&page, "lit").style.padding.left), 3.0);
    let calc = &node(&page, "calc").style;
    assert_eq!((px(calc.padding.left), px(calc.width), px(calc.row_gap)), (0.0, 0.0, 0.0));
    assert_eq!(px(calc.margin.left), -4.0);
    let scalpel = &node(&page, "scalpel").style;
    assert_eq!((px(scalpel.padding.left), px(scalpel.padding.right)), (0.0, 138.0));
}

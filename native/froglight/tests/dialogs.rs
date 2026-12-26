//! The system's dialogs through the built froglight (a hidden window, scripted input), answered by
//! `LILYFRAME_DIALOG_ANSWER` as the user would answer them: shown on the user's gesture only, one a gesture, and what is
//! chosen there is the page's (granted: it writes the file it was given), and the app's again at its next start
//! (`remembered.rs`). Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and
//! passes.
use std::process::Command;

/// A page that asks for the save dialog once loaded (no gesture: refused; the host's powers are the page's once it is
/// set up) and at each press (the gesture), then writes what it was given; it says each answer on the console.
const PAGE: &str = "<!DOCTYPE html><html><body style=\"margin:0\"><div id=\"b\" style=\"width:600px;height:400px\"></div><script>
var dialog, fs;
var ask = function (when) {
  dialog.showSaveDialog({ title: 'Save As', defaultPath: 'proposed.txt' }).then(function (r) {
    console.log('PROBE ' + when + ' canceled=' + r.canceled + ' path=' + r.filePath);
    if (!r.canceled) {
      fs.writeFile(r.filePath, new TextEncoder().encode('written by the page'));
      console.log('PROBE wrote ' + new TextDecoder().decode(fs.readFile(r.filePath)));
    }
  }, function (e) { console.log('PROBE ' + when + ' refused ' + e.name); }).catch(function (e) { console.log('PROBE ' + when + ' failed ' + e); });
};
addEventListener('load', function () {
  var powers = globalThis.lilyframe;
  console.log('PROBE powers ' + (powers ? Object.keys(powers).join(',') : 'none'));
  dialog = powers.dialog; fs = powers.fs;
  ask('load');
});
document.getElementById('b').addEventListener('mousedown', function () { ask('press'); ask('again'); });
</script></body></html>";

/// froglight's output with this answer for the dialog, or None when the bridge and the engine are not both named.
fn run(name: &str, answer: &str) -> Option<String> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let root = std::env::temp_dir().join(format!("froglight-dialogs-{name}-{}", std::process::id()));
    let site = root.join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), PAGE).unwrap();
    let answer = answer.replace("{root}", &root.to_string_lossy());
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", "index.html", "--size", "600x400", "--app", "--hidden", "--exit-after", "8"])
        // (A folder of its own and not the one the dialog answers with: the page reaches that only by the dialog.)
        .arg("--grant")
        .arg(format!("fs={}", site.display()))
        .args(["--wait", "500", "--click", "300,200", "--wait", "500"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("LILYFRAME_DIALOG_ANSWER", answer)
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&root);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    Some(text)
}

#[test]
fn the_save_dialog_comes_on_a_gesture_once_and_gives_the_page_the_file_chosen() {
    let Some(text) = run("save", "{root}/chosen.txt") else { return };
    assert!(text.contains("PROBE load refused NotAllowedError"), "no gesture yet: refused {text}");
    assert!(text.contains("PROBE again refused NotAllowedError"), "one dialog a gesture: {text}");
    assert!(text.contains("canceled=false path="), "{text}");
    assert!(text.contains("chosen.txt"), "the answer is the path chosen: {text}");
    assert!(text.contains("PROBE wrote written by the page"), "the file chosen is the page's: {text}");
    assert!(text.contains("default_path: Some(\"proposed.txt\")"), "the dialog was asked with the page's options: {text}");
}

#[test]
fn a_cancelled_save_dialog_gives_nothing() {
    let Some(text) = run("cancel", "") else { return };
    assert!(text.contains("PROBE press canceled=true path="), "{text}");
    assert!(!text.contains("PROBE wrote"), "{text}");
}

/// A page that reads `note.txt` in `folder` once loaded (refused unless that folder is the page's) and asks for a
/// folder at each press.
fn reading_page(folder: &std::path::Path) -> String {
    format!(
        "<!DOCTYPE html><html><body style=\"margin:0\"><div id=\"b\" style=\"width:600px;height:400px\"></div><script>
var powers;
addEventListener('load', function () {{
  powers = globalThis.lilyframe;
  try {{ console.log('PROBE read ' + new TextDecoder().decode(powers.fs.readFile({:?} + '/note.txt'))); }}
  catch (e) {{ console.log('PROBE read refused ' + e); }}
}});
document.getElementById('b').addEventListener('mousedown', function () {{
  powers.dialog.showOpenDialog({{ properties: ['openDirectory'] }}).then(function (r) {{ console.log('PROBE chose ' + r.filePaths); }});
}});
</script></body></html>",
        folder.to_string_lossy()
    )
}

/// froglight on `site` (made with `page`), its choices kept in `chosen` (LILYFRAME_CHOSEN), the dialog answered by
/// `answer` when there is one.
fn run_site(site: &std::path::Path, page: &str, chosen: &std::path::Path, answer: Option<&std::path::Path>) -> Option<String> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    std::fs::create_dir_all(site).unwrap();
    std::fs::write(site.join("index.html"), page).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_froglight"));
    command
        .arg("--site")
        .arg(site)
        .args(["--page", "index.html", "--size", "600x400", "--app", "--hidden", "--exit-after", "8"])
        .arg("--grant")
        .arg(format!("fs={}", site.display()))
        .args(["--wait", "500", "--click", "300,200", "--wait", "500"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("LILYFRAME_CHOSEN", chosen);
    match answer {
        Some(a) => command.env("LILYFRAME_DIALOG_ANSWER", a),
        None => command.env("LILYFRAME_DIALOG_ANSWER", ""),
    };
    let out = command.output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    Some(text)
}

#[test]
fn a_folder_chosen_is_the_apps_again_at_its_next_start_and_no_other_apps() {
    let root = std::env::temp_dir().join(format!("froglight-dialogs-remembered-{}", std::process::id()));
    let (picked, chosen) = (root.join("picked"), root.join("data").join("chosen.txt"));
    std::fs::create_dir_all(&picked).unwrap();
    std::fs::write(picked.join("note.txt"), "kept from last time").unwrap();
    // (Named as a dialog names it: without the `\\?\` Windows puts before, under which a `/` separates nothing.)
    let picked = std::fs::canonicalize(&picked).unwrap();
    let picked = std::path::PathBuf::from(picked.to_string_lossy().trim_start_matches(r"\\?\"));
    let page = reading_page(&picked);

    let Some(first) = run_site(&root.join("app"), &page, &chosen, Some(&picked)) else { return };
    assert!(first.contains("PROBE read refused"), "not the page's before it is chosen: {first}");
    assert!(first.contains(&format!("PROBE chose {}", picked.display())), "{first}");
    let Some(again) = run_site(&root.join("app"), &page, &chosen, None) else { return };
    assert!(again.contains("PROBE read kept from last time"), "chosen last time: the app's again {again}");
    let Some(other) = run_site(&root.join("another app"), &page, &chosen, None) else { return };
    assert!(other.contains("PROBE read refused"), "another app's choice is not this one's: {other}");
    let _ = std::fs::remove_dir_all(&root);
}

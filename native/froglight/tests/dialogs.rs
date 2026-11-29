//! The system's dialogs through the built froglight (a hidden window, scripted input), answered by
//! `LILYFRAME_DIALOG_ANSWER` as the user would answer them: shown on the user's gesture only, one a gesture, and what is
//! chosen there is the page's (granted: it writes the file it was given). Needs the bridge in FROG_JSBRIDGE and the
//! engine in FROG_ENGINE; without them it says so and passes.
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

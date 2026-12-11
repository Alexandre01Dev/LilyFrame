//! `--type` types as the user types: each character a key pressed and released through the page's scripts, so a
//! capture shows a page answering it (keydown, beforeinput, input, keyup). It wrote straight into the field before, which
//! no listener heard (the Studio's Tests screen, 11/12). Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE;
//! without them it says so and passes.
use std::process::Command;

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
input{position:absolute;left:10px;top:10px;width:150px;height:24px}</style></head><body><input id="i">
<script>const i=document.getElementById('i');
['keydown','beforeinput','input','keyup'].forEach(t=>i.addEventListener(t,e=>console.log('heard '+t+' '+(e.key||e.data||'')+' value='+i.value)));
</script></body></html>"#;

#[test]
fn typed_text_reaches_the_page_s_listeners() {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return;
    };
    let folder = std::env::temp_dir().join(format!("froglight-typed-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), PAGE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .current_dir(&folder)
        .arg("--site")
        .arg(&folder)
        .args(["--page", "index.html", "--size", "200x60", "--click", "80,22", "--type", "aB"])
        .args(["--capture", "shot.bmp", "--frames", "20"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&folder);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    for heard in ["heard keydown a", "heard beforeinput a", "heard input a value=a", "heard keyup a", "heard input B value=aB"] {
        assert!(text.contains(heard), "{heard}: {text}");
    }
}

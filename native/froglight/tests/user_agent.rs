//! The user's own user agent through the built froglight (a hidden window): `--user-agent` is every page's
//! navigator.userAgent, trimmed, as Chromium's `--user-agent` switch is; blank or absent, the bridge says its own. Needs
//! the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and passes.
use std::process::Command;

/// A page that says its user agent and appVersion on the console once loaded.
const PAGE: &str = "<!DOCTYPE html><html><body><script>
addEventListener('load', function () { console.log('PROBE ua=' + navigator.userAgent + '| version=' + navigator.appVersion + '|'); });
</script></body></html>";

/// froglight's output with these extra arguments, or None when the bridge and the engine are not both named.
fn run(name: &str, extra: &[&str]) -> Option<String> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let site = std::env::temp_dir().join(format!("froglight-user-agent-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), PAGE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", "index.html", "--size", "400x300", "--app", "--hidden", "--exit-after", "6"])
        .args(extra)
        .args(["--wait", "300"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env_remove("LILYFRAME_USER_AGENT")
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&site);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    Some(text)
}

#[test]
fn the_users_own_user_agent_is_the_pages() {
    let Some(text) = run("own", &["--user-agent", "  Mine/7.1 (Own) Thing/2  "]) else { return };
    assert!(text.contains("PROBE ua=Mine/7.1 (Own) Thing/2| version=7.1 (Own) Thing/2|"), "{text}");
}

#[test]
fn without_one_or_blank_the_bridge_says_its_own() {
    for (name, extra) in [("none", &[][..]), ("blank", &["--user-agent", "   "][..])] {
        let Some(text) = run(name, extra) else { return };
        assert!(text.contains("PROBE ua=Mozilla/5.0 (") && text.contains("LilyFrame/1.0 Safari/537.36|"), "{name}: {text}");
    }
}

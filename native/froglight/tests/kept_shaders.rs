//! Windows: an application keeps what Direct3D compiles of its WebGL shaders, in the user's folder, and a page of the web keeps
//! nothing of its own there: the time a shader takes would tell it what another site has drawn. The same page is opened both ways,
//! each with a user's folder of its own, empty: what the application keeps shows that the other's nothing means something.
//! Needs the bridge in FROG_JSBRIDGE, the engine in FROG_ENGINE and ANGLE's folder in GRAPHIC_ANGLE; without them it says so and
//! passes.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><canvas id="c" width="64" height="64"></canvas><script>
const gl = document.getElementById('c').getContext('webgl2');
const p = gl.createProgram();
for (const [kind, text] of [[gl.VERTEX_SHADER, '#version 300 es\nvoid main() { gl_Position = vec4(gl_VertexID == 1 ? 3 : -1, gl_VertexID == 2 ? 3 : -1, 0, 1); }'],
                            [gl.FRAGMENT_SHADER, '#version 300 es\nprecision highp float; out vec4 o; void main() { o = vec4(0, 1, 0, 1); }']]) {
  const s = gl.createShader(kind); gl.shaderSource(s, text); gl.compileShader(s); gl.attachShader(p, s);
}
gl.linkProgram(p); gl.useProgram(p); gl.drawArrays(gl.TRIANGLES, 0, 3);
const px = new Uint8Array(4); gl.readPixels(9, 9, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
console.log('painted ' + Array.from(px).join(','));
</script>"#;

/// The files under a folder that are WebGL stages: graphic_angle's names, 40 figures (the engine's own have 16).
fn stages(folder: &Path) -> usize {
    let (mut found, mut left) = (0, vec![folder.to_path_buf()]);
    while let Some(folder) = left.pop() {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if file.path().is_dir() {
                left.push(file.path());
            } else if name.len() >= 45 && name.as_bytes()[..40].iter().all(u8::is_ascii_hexdigit) {
                found += 1;
            }
        }
    }
    found
}

#[test]
fn only_an_application_keeps_its_shaders() {
    let (Some(bridge), Some(engine), Some(angle)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE"), std::env::var_os("GRAPHIC_ANGLE")) else {
        eprintln!("FROG_JSBRIDGE, FROG_ENGINE and GRAPHIC_ANGLE not all set: froglight not run");
        return;
    };
    let top = std::env::temp_dir().join(format!("froglight-kept-shaders-{}", std::process::id()));
    let site = top.join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), PAGE).unwrap();
    let opened = |user: &str, more: &[&str]| -> PathBuf {
        let user = top.join(user);
        std::fs::create_dir_all(&user).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
            .current_dir(&site)
            .arg("--site")
            .arg(&site)
            .args(["--page", "index.html", "--size", "100x100", "--exit-after", "6"])
            .args(more)
            .env("FROG_JSBRIDGE", &bridge)
            .env("FROG_ENGINE", &engine)
            .env("GRAPHIC_ANGLE", &angle)
            .env("LOCALAPPDATA", &user)
            .env_remove("FROG_SHADER_CACHE")
            .output()
            .unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(text.contains("painted 0,255,0,255"), "{text}");
        user
    };
    assert_eq!(stages(&opened("of the web", &[])), 0);
    assert_eq!(stages(&opened("of an application", &["--app"])), 2);
    std::fs::remove_dir_all(&top).unwrap();
}

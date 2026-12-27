//! A canvas's picture handed over as a texture of the GPU's instead of its pixels (Windows): what stands for them is a
//! mark at their start, that this process alone can write. A page's WebGL draws on a device of its own (ANGLE's) and the
//! page is drawn by another: each picture went through the CPU, read back, copied three times and uploaded, 9 of the
//! 18 ms of each frame of a full-window scene.
//!
//! Who shows the canvases says that it opens such textures by putting a secret in the process's environment, once
//! (`WANTED`), before the first; it takes it away when one could not be opened: pixels then come as before.

/// The variable: 32 hexadecimal digits, chosen anew by each process.
pub const WANTED: &str = "LILYFRAME_WEBGL_SHARES";
/// The secret, then the handle.
pub const MARK: usize = 40;

fn secret() -> Option<[u8; 32]> {
    let said = std::env::var_os(WANTED)?;
    said.to_str()?.as_bytes().try_into().ok()
}

/// Whether the canvases' pictures are to be handed over so.
pub fn wanted() -> bool {
    cfg!(windows) && secret().is_some()
}

/// Has `out`, a picture's pixels, stand for the texture of `handle`. Whether it does.
pub fn mark(out: &mut [u8], handle: u64) -> bool {
    let (Some(secret), Some(to)) = (secret(), out.get_mut(..MARK)) else { return false };
    to[..32].copy_from_slice(&secret);
    to[32..].copy_from_slice(&handle.to_le_bytes());
    true
}

/// The texture these pixels stand for, when they are `mark`'s.
pub fn marked(pixels: &[u8]) -> Option<u64> {
    let mark = pixels.get(..MARK)?;
    (cfg!(windows) && mark[..32] == secret()?).then(|| u64::from_le_bytes(mark[32..].try_into().unwrap()))
}

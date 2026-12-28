//! A canvas's picture handed over as a texture of the GPU's instead of its pixels (Windows, macOS): what stands for them is
//! a mark at their start, that this process alone can write. A page's WebGL draws on a device of its own (ANGLE's) and the
//! page is drawn by another: each picture went through the CPU, read back, copied three times and uploaded, 9 of the
//! 18 ms of each frame of a full-window scene.
//!
//! Who shows the canvases says that it opens such textures by putting a secret in the process's environment, once
//! (`WANTED`), before the first; it takes it away when one could not be opened: pixels then come as before.

/// The variable: 32 hexadecimal digits, chosen anew by each process.
pub const WANTED: &str = "LILYFRAME_WEBGL_SHARES";
/// The secret, the handle, then on macOS its serial number and what to wait for.
pub const MARK: usize = if cfg!(target_os = "macos") { 64 } else { 40 };
/// The room a page's script gives for a mark alone (`Context::present_marked`; webgl.js says the same number): enough on
/// every system.
pub const ROOM: usize = 64;
const _: () = assert!(MARK <= ROOM);

/// A picture on the graphics card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texture {
    /// Windows: the shared texture's handle. macOS: the system's number for its IOSurface.
    pub handle: u64,
    /// macOS: the surface's serial number, no other's (the system's is given again). Windows: 0.
    pub serial: u64,
    /// macOS: the `id<MTLSharedEvent>`, alive as long as the process, and the value it has once the picture is whole.
    /// Windows: zeros (the texture's own lock says it).
    pub ready: (u64, u64),
}

/// What keeps a texture's memory past the context that drew it.
pub type Kept = std::sync::Arc<dyn std::any::Any + Send + Sync>;

impl Texture {
    /// What it is opened by (macOS: an IOSurfaceRef), and what keeps that alive where something must. None when the texture
    /// is gone: a mark may come long after (a canvas put back in its page gives its last one again).
    pub fn open(&self) -> Option<(u64, Option<Kept>)> {
        #[cfg(target_os = "macos")]
        return graphic_angle::Kept::find((self.handle as u32, self.serial)).map(|kept| (kept.io_surface() as u64, Some(std::sync::Arc::new(kept) as Kept)));
        #[cfg(not(target_os = "macos"))]
        Some((self.handle, None))
    }
}

fn secret() -> Option<[u8; 32]> {
    let said = std::env::var_os(WANTED)?;
    said.to_str()?.as_bytes().try_into().ok()
}

/// Whether the canvases' pictures are to be handed over so.
pub fn wanted() -> bool {
    cfg!(any(windows, target_os = "macos")) && secret().is_some()
}

/// Has `out`, a picture's pixels, stand for `texture`. Whether it does.
pub fn mark(out: &mut [u8], texture: Texture) -> bool {
    let (Some(secret), Some(to)) = (secret(), out.get_mut(..MARK)) else { return false };
    to[..32].copy_from_slice(&secret);
    for (to, said) in to[32..].chunks_exact_mut(8).zip([texture.handle, texture.serial, texture.ready.0, texture.ready.1]) {
        to.copy_from_slice(&said.to_le_bytes());
    }
    true
}

/// The texture these pixels stand for, when they are `mark`'s.
pub fn marked(pixels: &[u8]) -> Option<Texture> {
    let mark = pixels.get(..MARK)?;
    if !wanted() || mark[..32] != secret()? {
        return None;
    }
    let said = |at: usize| mark.get(32 + at * 8..40 + at * 8).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap()));
    Some(Texture { handle: said(0), serial: said(1), ready: (said(2), said(3)) })
}

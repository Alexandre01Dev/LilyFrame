//! What a page asks before it plays (`canPlayType`, `MediaSource.isTypeSupported`, `mediaCapabilities`): a MIME type
//! and its `codecs` (RFC 6381), answered from what this host reads and what its platform decodes.

use super::Codec;

/// `canPlayType`'s answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    No,
    Maybe,
    Probably,
}

impl Support {
    pub fn text(self) -> &'static str {
        match self {
            Support::No => "",
            Support::Maybe => "maybe",
            Support::Probably => "probably",
        }
    }
}

/// A MIME type's essence and parameters, lower-cased but the parameters' values.
pub struct Mime {
    pub essence: String,
    pub params: Vec<(String, String)>,
}

impl Mime {
    pub fn parse(text: &str) -> Option<Mime> {
        let text = text.trim_matches([' ', '\t', '\n', '\r', '\x0C']);
        let (essence, mut rest) = text.split_once(';').unwrap_or((text, ""));
        let essence = essence.trim_end().to_ascii_lowercase();
        let (kind, sub) = essence.split_once('/')?;
        let token = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
        if !token(kind) || !token(sub) {
            return None;
        }
        let mut params: Vec<(String, String)> = Vec::new();
        while !rest.is_empty() {
            rest = rest.trim_start_matches([' ', '\t', '\n', '\r']);
            let end = rest.find([';', '=']).unwrap_or(rest.len());
            let name = rest[..end].to_ascii_lowercase();
            rest = &rest[end..];
            let Some(after) = rest.strip_prefix('=') else {
                rest = rest.strip_prefix(';').unwrap_or("");
                continue;
            };
            let value = if let Some(quoted) = after.strip_prefix('"') {
                let end = quoted.find('"').unwrap_or(quoted.len());
                let after = &quoted[end..];
                rest = after.split_once(';').map_or("", |r| r.1);
                quoted[..end].to_owned()
            } else {
                let (v, r) = after.split_once(';').unwrap_or((after, ""));
                rest = r;
                v.trim_end().to_owned()
            };
            if token(&name) && !params.iter().any(|p| p.0 == name) {
                params.push((name, value));
            }
        }
        Some(Mime { essence, params })
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|p| p.0 == name).map(|p| p.1.as_str())
    }
}

/// The codecs a `codecs` parameter names. None: one that is no codec of this host's, or a profile it does not decode.
pub fn codecs(list: &str) -> Option<Vec<Codec>> {
    list.split(',').map(|c| codec(c.trim())).collect()
}

/// One codec by its RFC 6381 name.
pub fn codec(name: &str) -> Option<Codec> {
    let mut parts = name.split('.');
    let hex = |s: &str| (!s.is_empty() && s.len() <= 6).then(|| u32::from_str_radix(s, 16).ok()).flatten();
    Some(match parts.next()? {
        // avc1.PPCCLL: baseline, main, extended's subset, high; up to level 5.2, the last whose pictures the hardware
        // decoders take whole. (The older avc1.PP.LL, in decimal, too.)
        "avc1" | "avc3" => {
            let (first, second) = (parts.next(), parts.next());
            let (profile, level) = match (first?, second) {
                (all, None) if all.len() == 6 => (hex(all)? >> 16, hex(all)? & 0xFF),
                (p, Some(l)) => (p.parse().ok()?, l.parse().ok()?),
                _ => return None,
            };
            (matches!(profile, 66 | 77 | 88 | 100) && (9..=52).contains(&level)).then_some(Codec::H264)?
        }
        // hvc1.P.CC.TLL.…: Main and Main 10, up to level 6.2 (30 times the level).
        "hvc1" | "hev1" => {
            let profile = parts.next()?;
            let level = parts.nth(1)?;
            let level: u32 = level.strip_prefix(['L', 'H'])?.parse().ok()?;
            (matches!(profile, "1" | "2") && (30..=186).contains(&level)).then_some(Codec::Hevc)?
        }
        // vp09.PP.LL.DD…: profile 0, eight bits (a profile 2 is HDR's, which nothing here shows as it should).
        "vp09" => {
            let (profile, level, depth) = (parts.next()?, parts.next()?.parse::<u32>().ok()?, parts.next()?);
            (profile == "00" && (10..=62).contains(&level) && depth == "08").then_some(Codec::Vp9)?
        }
        "vp9" => match parts.next() {
            None | Some("0") => Codec::Vp9,
            _ => return None,
        },
        "vp8" => Codec::Vp8,
        "vp08" => Codec::Vp8,
        "av01" => Codec::Av1,
        "mp4a" => {
            let (object, kind) = (parts.next()?, parts.next());
            match (object.to_ascii_lowercase().as_str(), kind) {
                // AAC-LC, HE-AAC, HE-AAC v2; xHE-AAC.
                ("40", Some("2" | "02" | "5" | "05" | "29" | "42")) | ("67", None) => Codec::Aac,
                ("69" | "6b", None) | ("40", Some("34")) => Codec::Mp3,
                _ => return None,
            }
        }
        "mp3" => Codec::Mp3,
        "opus" | "Opus" => Codec::Opus,
        "vorbis" => Codec::Vorbis,
        "flac" | "fLaC" => Codec::Flac,
        // WAV's own numbers: integers, floats.
        "1" | "3" => Codec::Pcm,
        _ => return None,
    })
}

/// The codecs a container may carry here; the one it always does, when it needs no `codecs`.
fn container(essence: &str) -> Option<(&'static [Codec], Option<Codec>)> {
    use Codec::*;
    Some(match essence {
        "video/mp4" | "video/x-m4v" => (&[H264, Hevc, Vp9, Av1, Aac, Mp3, Opus, Flac], None),
        "audio/mp4" | "audio/x-m4a" => (&[Aac, Mp3, Opus, Flac], None),
        "video/webm" => (&[Vp8, Vp9, Av1, Opus, Vorbis], None),
        "audio/webm" => (&[Opus, Vorbis], None),
        "audio/ogg" | "application/ogg" => (&[Opus, Vorbis, Flac], None),
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => (&[Pcm], None),
        "audio/mpeg" | "audio/mp3" | "audio/x-mp3" => (&[Mp3], Some(Mp3)),
        "audio/aac" | "audio/x-aac" | "audio/aacp" => (&[Aac], Some(Aac)),
        "audio/flac" | "audio/x-flac" => (&[Flac], Some(Flac)),
        _ => return None,
    })
}

/// `canPlayType`: whether a file of that type plays. `decodes`: what the platform decodes.
pub fn can_play(text: &str, decodes: &dyn Fn(Codec) -> bool) -> Support {
    let Some(mime) = Mime::parse(text) else { return Support::No };
    let Some((carries, always)) = container(&mime.essence) else { return Support::No };
    match mime.param("codecs") {
        None | Some("") => match always {
            Some(c) if decodes(c) => Support::Probably,
            Some(_) => Support::No,
            None => Support::Maybe,
        },
        Some(list) => match codecs(list) {
            Some(all) if all.iter().all(|c| carries.contains(c) && decodes(*c)) => Support::Probably,
            _ => Support::No,
        },
    }
}

/// The containers a Media Source is given here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segments {
    Mp4,
    WebM,
    /// MP3 or ADTS frames one after the other.
    Frames(Codec),
}

/// `MediaSource.isTypeSupported`: the segments such a type names, None when it is not played. A size, a rate or a
/// transfer function given as parameters (YouTube asks `width=…; height=…; framerate=…; eotf=…`) counts too.
pub fn segments(text: &str, decodes: &dyn Fn(Codec) -> bool) -> Option<Segments> {
    let mime = Mime::parse(text)?;
    let (carries, _) = container(&mime.essence)?;
    let kind = match mime.essence.as_str() {
        "video/mp4" | "audio/mp4" => Segments::Mp4,
        "video/webm" | "audio/webm" => Segments::WebM,
        "audio/mpeg" => Segments::Frames(Codec::Mp3),
        "audio/aac" => Segments::Frames(Codec::Aac),
        _ => return None,
    };
    if let Segments::Frames(c) = kind {
        return (mime.param("codecs").is_none_or(|l| l.is_empty() || codecs(l).is_some_and(|l| l == [c])) && decodes(c)).then_some(kind);
    }
    let list = codecs(mime.param("codecs")?)?;
    if list.is_empty() || !list.iter().all(|c| carries.contains(c) && decodes(*c)) {
        return None;
    }
    let number = |name| mime.param(name).map(|v: &str| v.trim().parse::<f64>().unwrap_or(f64::INFINITY));
    let (most_wide, most_high) = list.iter().find(|c| c.is_video()).map_or((f64::MAX, f64::MAX), |c| largest(*c));
    let within = |name, most: f64| number(name).is_none_or(|v| v <= most);
    (within("width", most_wide)
        && within("height", most_high)
        && within("framerate", 120.0)
        && within("channels", 8.0)
        && mime.param("eotf").is_none_or(|e| matches!(e, "bt709" | "bt601" | "srgb")))
    .then_some(kind)
}

/// The largest picture a codec's decoder takes (Apple's hardware decoders: H.264's level 5.2, 8K for the others).
pub fn largest(codec: Codec) -> (f64, f64) {
    if codec == Codec::H264 { (4096.0, 2304.0) } else { (8192.0, 4320.0) }
}

/// A VP9 key frame's shape (its uncompressed header, §6.2), as its decoder is set up (`vpcC`, the VP Codec ISO media
/// binding) and sized; None for another frame.
pub fn vp9_key_frame(b: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut at = 0usize;
    let mut bits = |n: usize| -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | u32::from(b.get(at / 8)? >> (7 - at % 8) & 1);
            at += 1;
        }
        Some(v)
    };
    if bits(2)? != 2 {
        return None;
    }
    let profile = bits(1)? | bits(1)? << 1;
    if profile == 3 && bits(1)? != 0 {
        return None;
    }
    // show_existing_frame, frame_type (0: key), show_frame, error_resilient_mode, the sync code.
    if bits(1)? != 0 || bits(1)? != 0 {
        return None;
    }
    bits(2)?;
    if bits(24)? != 0x49_83_42 {
        return None;
    }
    let depth = if profile >= 2 { if bits(1)? == 1 { 12 } else { 10 } } else { 8 };
    let space = bits(3)?;
    let (mut full, mut chroma) = (1, 3);
    if space != 7 {
        full = bits(1)?;
        chroma = 1;
        if profile & 1 != 0 {
            let (x, y) = (bits(1)?, bits(1)?);
            bits(1)?;
            chroma = match (x, y) {
                (1, 1) => 1,
                (1, 0) => 2,
                _ => 3,
            };
        }
    } else if profile & 1 == 0 {
        return None;
    } else {
        bits(1)?;
    }
    let (width, height) = (bits(16)? + 1, bits(16)? + 1);
    if !super::allowed_picture(width, height) {
        return None;
    }
    // (BT.601, 709, SMPTE 170, 240, BT.2020 as ISO 23001-8 numbers them.)
    let colour = match space {
        1 => 5,
        2 => 1,
        3 => 6,
        4 => 7,
        5 => 9,
        7 => 0,
        _ => 2,
    };
    // The lowest level that takes such a picture (the frame rate is not said).
    let area = u64::from(width) * u64::from(height);
    let level = [(36_864, 10), (122_880, 21), (552_960, 30), (983_040, 31), (2_228_224, 40), (8_912_896, 50)].iter().find(|l| area <= l.0).map_or(60, |l| l.1);
    let mut c = vec![1, 0, 0, 0, profile as u8, level, (depth << 4 | chroma << 1 | full) as u8, colour, colour.max(1), colour];
    c.extend([0, 0]);
    Some((c, width, height))
}

/// The units an avcC or an hvcC holds, each with its kind (H.264's sequence sets 7, picture sets 8; HEVC's 32 to 34, its
/// messages 39). None: cut short.
fn units<'a>(codec: Codec, setup: &'a [u8]) -> Option<Vec<(u8, &'a [u8])>> {
    let mut r = super::Bytes::new(setup);
    let mut out = Vec::new();
    let mut some = |r: &mut super::Bytes<'a>, kind: u8, n: u16| {
        for _ in 0..n {
            let size = r.u16()?;
            out.push((kind, r.take(usize::from(size))?));
        }
        Some(())
    };
    match codec {
        Codec::H264 => {
            r.skip(5)?;
            let n = r.u8()? & 0x1F;
            some(&mut r, 7, n.into())?;
            let n = r.u8()?;
            some(&mut r, 8, n.into())?;
        }
        Codec::Hevc => {
            r.skip(22)?;
            for _ in 0..r.u8()? {
                let (kind, n) = (r.u8()? & 0x3F, r.u16()?);
                some(&mut r, kind, n)?;
            }
        }
        _ => return None,
    }
    Some(out)
}

/// Whether an HEVC's hvcC says that its pictures carry an alpha (a second layer), and that their colours were multiplied
/// by it: its message of type 165, alpha_channel_info (its alpha_channel_use_idc 1), which Apple's encoders put there
/// with its parameter sets.
pub fn hevc_alpha(setup: &[u8]) -> Option<bool> {
    units(Codec::Hevc, setup)?.iter().filter(|(kind, unit)| *kind == 39 && unit.get(2) == Some(&165)).find_map(|(_, unit)| {
        let said = unit.get(4)?;
        (said & 0x80 == 0).then_some(said >> 4 & 7 == 1)
    })
}

/// The parameter sets of an H.264 or an HEVC (its first layer's: the second is an alpha's).
pub fn parameter_sets(codec: Codec, setup: &[u8]) -> Option<Vec<&[u8]>> {
    let first = |unit: &[u8]| codec == Codec::H264 || unit.len() > 2 && unit[0] & 1 == 0 && unit[1] >> 3 == 0;
    let all: Vec<&[u8]> = units(codec, setup)?.into_iter().filter(|(kind, unit)| *kind != 39 && !unit.is_empty() && first(unit)).map(|u| u.1).collect();
    (2..=64).contains(&all.len()).then_some(all)
}

/// A codec's name for a page (`SourceBuffer`'s tracks, the console).
pub fn name(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "avc1",
        Codec::Hevc => "hvc1",
        Codec::Vp8 => "vp8",
        Codec::Vp9 => "vp9",
        Codec::Av1 => "av01",
        Codec::Aac => "mp4a.40.2",
        Codec::Mp3 => "mp3",
        Codec::Opus => "opus",
        Codec::Vorbis => "vorbis",
        Codec::Flac => "flac",
        Codec::Pcm => "1",
    }
}

//! What a file given to others says of a font: a picture of a page (`bundle`'s FACE) names each face's file, and most of
//! those of a page set in the system's font are instances this machine made and keeps in its own cache, others are fonts its
//! user installed. Such a path is of no use on another machine, and says whose the first one is.
//!
//! So a font everyone has where it is (macOS's `/System/Library/Fonts`, Windows' own folder, Linux' `/usr`) is named by its
//! path, as before. Any other is named by the platform's face it is or was made of and by what was done to it:
//! `lily-face:system-ui`, then `weight 700` and `optical 36 auto` on lines of their own. Who opens the file does the same
//! again with its own font (`found`), by the functions a page's compilation calls. A font a page brings itself is neither:
//! `told` has no name for it.
//!
//! A reader that knows nothing of these names finds no path there, and sets the text in the page's font.

use crate::site::{face_file, platform_faces, register_site_face, site_face_file};
use crate::var_instance::{self, SizeBasis};

const MARK: &str = "lily-face:";
/// The most that is done to one face: a weight, an optical size, features, a size of its own, and room for as many again.
const MOST_STEPS: usize = 8;

/// What was done to a face to make another of it (`var_instance`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// `platform_weight`.
    Weight(i32),
    /// `optical_face`: the size, whether it sets the optical one, `font-variation-settings`.
    Optical(f64, bool, String),
    /// `featured_face`: `font-variant-numeric`, `font-feature-settings`.
    Features(String, String),
    /// `adjusted_face`.
    Adjusted(SizeBasis, f64),
}

const BASES: [(SizeBasis, &str); 5] = [
    (SizeBasis::ExHeight, "ex-height"),
    (SizeBasis::CapHeight, "cap-height"),
    (SizeBasis::ChWidth, "ch-width"),
    (SizeBasis::IcWidth, "ic-width"),
    (SizeBasis::IcHeight, "ic-height"),
];

impl Step {
    fn write(&self) -> String {
        // (A style's text on one line: the lines are the steps, a tab ends a word that may hold spaces.)
        let line = |text: &str| text.replace(char::is_control, " ");
        match self {
            Step::Weight(weight) => format!("weight {weight}"),
            Step::Optical(size, auto, settings) => format!("optical {size} {}\t{}", if *auto { "auto" } else { "none" }, line(settings)),
            Step::Features(numeric, settings) => format!("features {}\t{}", line(numeric), line(settings)),
            Step::Adjusted(basis, part) => format!("adjusted {} {part}", BASES.iter().find(|b| b.0 == *basis).map_or("ex-height", |b| b.1)),
        }
    }

    fn read(line: &str) -> Option<Step> {
        let (kind, rest) = line.split_once(' ')?;
        Some(match kind {
            "weight" => Step::Weight(rest.parse().ok().filter(|w| (1..=1000).contains(w))?),
            "optical" => {
                let (size, settings) = rest.split_once('\t')?;
                let (size, auto) = size.split_once(' ')?;
                Step::Optical(size.parse().ok().filter(|s| (0.0..=16384.0).contains(s))?, auto == "auto", settings.to_owned())
            }
            "features" => {
                let (numeric, settings) = rest.split_once('\t')?;
                Step::Features(numeric.to_owned(), settings.to_owned())
            }
            "adjusted" => {
                let (basis, part) = rest.split_once(' ')?;
                Step::Adjusted(BASES.iter().find(|b| b.1 == basis)?.0, part.parse().ok().filter(|p| (0.0..=100.0).contains(p))?)
            }
            _ => return None,
        })
    }

    /// The face this makes of `face` on this machine; None when it changes nothing of it here.
    fn take(&self, face: &str) -> Option<String> {
        match self {
            Step::Weight(weight) => var_instance::platform_weight(face, *weight).or_else(|| {
                // (Where the system's font is not one variable file: its bold one.)
                let bold = format!("{face} bold");
                (*weight >= 600 && platform_faces().contains_key(&bold)).then_some(bold)
            }),
            Step::Optical(size, auto, settings) => var_instance::optical_face(face, *size, *auto, settings),
            Step::Features(numeric, settings) => var_instance::featured_face(face, numeric, settings),
            Step::Adjusted(basis, part) => var_instance::adjusted_face(face, *basis, *part),
        }
    }
}

/// How a file given to others names the font `file`, which the page's `face` is drawn in here: its path where that is the
/// same for everyone (or there is none), else what it is. None for a font that is no platform's (a page's own, one chosen for this machine).
pub fn told(face: &str, file: &str) -> Option<String> {
    if file.is_empty() || everyones(file) {
        return Some(file.to_owned());
    }
    let faces = platform_faces();
    let (base, steps) = var_instance::made_of(face)?;
    // (The page's own font has no name, and may be any of the machine's: `site::default_font_file`.)
    let base = if face.is_empty() {
        let same = |name: &&String| faces.get(*name).is_some_and(|f| f == file);
        let named = "times new roman".to_owned();
        if same(&&named) { named } else { faces.keys().filter(same).min()?.clone() }
    } else {
        base
    };
    let own = faces.get(&base)?;
    if site_face_file(&base).is_some() || steps.len() > MOST_STEPS || (steps.is_empty() && own != file) {
        return None;
    }
    let mut out = format!("{MARK}{base}");
    for step in &steps {
        out.push('\n');
        out.push_str(&step.write());
    }
    Some(out)
}

/// The platform's face a name `told` gave is, nothing done to it; None for a path or a face made of one.
pub fn platform_face(told: &str) -> Option<&str> {
    told.strip_prefix(MARK).filter(|rest| !rest.contains('\n'))
}

/// Whether a name `told` gave is of a face made of a platform's: `found` makes it again, and writes it in the font cache.
pub fn is_made(told: &str) -> bool {
    told.starts_with(MARK) && told.contains('\n')
}

/// The file here of the font `told` names, for the page's `face`: a path as it is; else the platform's face, and what was
/// done to it done again. The faces made are registered as a page's compilation registers them, `face` among them. A step
/// this machine's font does not take is left out (no variable system font, a cache nothing is written to). None when this
/// machine has no such face.
pub fn found(face: &str, told: &str) -> Option<String> {
    let Some(rest) = told.strip_prefix(MARK) else { return Some(told.to_owned()) };
    let mut lines = rest.split('\n');
    let base = lines.next()?;
    let mut now = base.to_owned();
    platform_faces().get(base)?;
    for line in lines.take(MOST_STEPS) {
        if let Some(made) = Step::read(line).and_then(|step| step.take(&now)) {
            now = made;
        }
    }
    let file = face_file(&now)?;
    // (Named otherwise here: another version of the font, which has other axes.)
    if now != face && !face.is_empty() && base != face {
        register_site_face(face, &file);
        // (Of the platform's face itself, never of one made of it, which `face` may be on the way to.)
        var_instance::made_from(face, base);
    }
    Some(file)
}

/// Whether a font file is at the same place on every machine of its system, and its path says nothing of whose this one is.
fn everyones(file: &str) -> bool {
    let plain = |path: &str| if cfg!(windows) { path.replace('\\', "/").to_ascii_lowercase() } else { path.to_owned() };
    let path = plain(file);
    let under = |folder: &str| {
        let folder = plain(folder);
        let folder = folder.trim_end_matches('/');
        !folder.is_empty() && path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
    };
    if path.split('/').any(|part| part == "..") || ["HOME", "USERPROFILE", "LILYFRAME_CACHE"].iter().any(|name| std::env::var(name).is_ok_and(|own| under(&own))) {
        return false;
    }
    if cfg!(windows) {
        let windows = std::env::var("WINDIR").or_else(|_| std::env::var("SystemRoot")).unwrap_or_else(|_| "C:/Windows".into());
        return under(&format!("{windows}/Fonts"));
    }
    let folders: &[&str] = match () {
        () if cfg!(target_os = "macos") => &["/System", "/Library"],
        () if cfg!(target_os = "android") => &["/system", "/product"],
        () => &["/usr"],
    };
    folders.iter().any(|folder| under(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_read_as_it_was_written() {
        for step in [
            Step::Weight(700),
            Step::Optical(36.25, true, String::new()),
            Step::Optical(17.0, false, "\"wght\" 650, \"GRAD\" 400".to_owned()),
            Step::Features("tabular-nums slashed-zero".to_owned(), "\"ss01\" 1".to_owned()),
            Step::Adjusted(SizeBasis::CapHeight, 0.7),
        ] {
            assert_eq!(Step::read(&step.write()), Some(step));
        }
        // (A line of the style is no line of the name.)
        assert_eq!(Step::read(&Step::Features(String::new(), "\"a\"\n1\t2".to_owned()).write()), Some(Step::Features(String::new(), "\"a\" 1 2".to_owned())));
        for bad in ["", "weight", "weight x", "weight 0", "optical 12 auto", "optical NaN auto\t", "optical -1 auto\t", "adjusted ex 1", "run 1"] {
            assert_eq!(Step::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_path_is_told_as_it_is_only_where_everyone_has_it() {
        let system = if cfg!(windows) {
            format!("{}\\Fonts\\arial.ttf", std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()))
        } else if cfg!(target_os = "macos") {
            "/System/Library/Fonts/Helvetica.ttc#1".to_owned()
        } else if cfg!(target_os = "android") {
            "/system/fonts/Roboto-Regular.ttf".to_owned()
        } else {
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".to_owned()
        };
        assert_eq!(told("any", &system).as_ref(), Some(&system));
        assert_eq!(found("any", &system), Some(system));
        for own in ["/Users/maker/Library/Fonts/Mine.ttf", "/home/maker/.fonts/Mine.ttf", "C:\\Users\\maker\\Mine.ttf", "/usr/../home/maker/Mine.ttf", "/Systems/Mine.ttf"] {
            assert_eq!(told("a face nobody has", own), None, "{own}");
        }
    }

    /// The system's font at a weight, at an optical size and with tabular figures: told without this machine's cache, and
    /// found again as the same file, the face as the page names it.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_face_made_of_the_systems_is_told_by_what_it_is() {
        let Some(own) = platform_faces().get("system-ui").filter(|file| file.ends_with("/SFNS.ttf")) else { return };
        assert_eq!(told("system-ui", own).as_ref(), Some(own));
        let bold = var_instance::platform_weight("system-ui", 700).unwrap();
        let large = var_instance::optical_face(&bold, 36.0, true, "").unwrap();
        let figures = var_instance::featured_face(&large, "tabular-nums", "").unwrap();
        for (face, name) in [
            (&bold, "lily-face:system-ui\nweight 700"),
            (&large, "lily-face:system-ui\nweight 700\noptical 36 auto\t"),
            (&figures, "lily-face:system-ui\nweight 700\noptical 36 auto\t\nfeatures tabular-nums\t"),
        ] {
            let file = face_file(face).unwrap();
            assert_eq!(told(face, &file).as_deref(), Some(name));
            assert_eq!(found(face, name), Some(file));
        }
        // A font without the face, or a step it cannot take: none, and the face without that step.
        assert_eq!(found("x", "lily-face:no such face\nweight 700"), None);
        let plain = found("of another machine", "lily-face:system-ui\nweight 400\nspin 3").unwrap();
        assert_eq!(&plain, own);
        assert_eq!(face_file("of another machine").as_ref(), Some(own));
        assert_eq!(var_instance::base_face("of another machine"), "system-ui");
    }

    #[test]
    fn a_pages_own_font_has_no_name() {
        register_site_face("told face test", "/Users/maker/site/Own.ttf");
        assert_eq!(told("told face test", "/Users/maker/site/Own.ttf"), None);
        // Nor what is made of it.
        var_instance::made_from("told face test bold", "told face test");
        assert_eq!(told("told face test bold", "/Users/maker/.cache/lilyframe/fonts/1-4-made-bold.ttf"), None);
    }
}

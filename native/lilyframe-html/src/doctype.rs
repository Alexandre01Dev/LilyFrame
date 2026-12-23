//! A document type declaration, and the mode it puts its document in (HTML §13.2.6.4.1).

/// How a document is laid out, by its doctype.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    #[default]
    NoQuirks = 0,
    Quirks = 1,
    LimitedQuirks = 2,
}

/// A doctype as the tokenizer reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doctype {
    pub name: Option<String>,
    pub public: Option<String>,
    pub system: Option<String>,
    pub force_quirks: bool,
    /// What the source has between `<!doctype` and `>`, without the white space around it.
    pub source: String,
}

fn space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' ')
}

/// A keyword the text starts with, whatever its case: what follows it.
fn after_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(keyword.len())?;
    start.eq_ignore_ascii_case(keyword).then_some(rest)
}

/// A quoted identifier the text starts with: it, whether its quote is closed, and what follows.
fn quoted(text: &str) -> Option<(&str, bool, &str)> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let text = &text[1..];
    Some(match text.split_once(quote) {
        Some((identifier, rest)) => (identifier, true, rest),
        None => (text, false, ""),
    })
}

impl Doctype {
    /// Reads what a `<!doctype` has up to its `>` (or, not `closed`, to the end of the input). A `>` ends a doctype in
    /// each of its states, in an identifier's quotes too, so its text is known before it is read.
    pub fn read(source: &str, closed: bool) -> Doctype {
        let mut doctype = Doctype { source: source.trim_matches(space).to_string(), force_quirks: !closed, ..Doctype::default() };
        let text = source.trim_start_matches(space);
        if text.is_empty() {
            doctype.force_quirks = true;
            return doctype;
        }
        let (name, rest) = text.split_at(text.find(space).unwrap_or(text.len()));
        doctype.name = Some(name.to_ascii_lowercase());
        let rest = rest.trim_start_matches(space);
        if rest.is_empty() {
            return doctype;
        }
        let mut rest = if let Some(rest) = after_keyword(rest, "public") {
            let Some((public, whole, rest)) = quoted(rest.trim_start_matches(space)) else {
                doctype.force_quirks = true;
                return doctype;
            };
            doctype.public = Some(public.to_string());
            if !whole {
                doctype.force_quirks = true;
                return doctype;
            }
            let rest = rest.trim_start_matches(space);
            if rest.is_empty() {
                return doctype;
            }
            rest
        } else if let Some(rest) = after_keyword(rest, "system") {
            rest.trim_start_matches(space)
        } else {
            doctype.force_quirks = true;
            return doctype;
        };
        let Some((system, whole, after)) = quoted(rest) else {
            doctype.force_quirks = true;
            return doctype;
        };
        doctype.system = Some(system.to_string());
        rest = after.trim_start_matches(space);
        // (Something after the system identifier is an error that changes nothing: the end of the input in it neither.)
        doctype.force_quirks = !whole || (!closed && rest.is_empty());
        doctype
    }

    /// The document's mode.
    pub fn mode(&self) -> Mode {
        if self.force_quirks || self.name.as_deref() != Some("html") {
            return Mode::Quirks;
        }
        let starts = |text: &str, prefix: &str| after_keyword(text, prefix).is_some();
        if let Some(public) = &self.public {
            if QUIRKS_IDENTIFIERS.iter().any(|q| public.eq_ignore_ascii_case(q)) || QUIRKS_PREFIXES.iter().any(|q| starts(public, q)) {
                return Mode::Quirks;
            }
            // (Chromium 152 takes an empty system identifier for none, where the standard asks whether there is one.)
            if starts(public, "-//w3c//dtd html 4.01 frameset//") || starts(public, "-//w3c//dtd html 4.01 transitional//") {
                return if self.system.as_deref().unwrap_or("").is_empty() { Mode::Quirks } else { Mode::LimitedQuirks };
            }
            if starts(public, "-//w3c//dtd xhtml 1.0 frameset//") || starts(public, "-//w3c//dtd xhtml 1.0 transitional//") {
                return Mode::LimitedQuirks;
            }
        }
        if self.system.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd")) {
            return Mode::Quirks;
        }
        Mode::NoQuirks
    }
}

const QUIRKS_IDENTIFIERS: &[&str] = &["-//w3o//dtd w3 html strict 3.0//en//", "-/w3c/dtd html 4.0 transitional/en", "html"];
const QUIRKS_PREFIXES: &[&str] = &[
    "+//silmaril//dtd html pro v0r11 19970101//", "-//as//dtd html 3.0 aswedit + extensions//",
    "-//advasoft ltd//dtd html 3.0 aswedit + extensions//", "-//ietf//dtd html 2.0 level 1//", "-//ietf//dtd html 2.0 level 2//",
    "-//ietf//dtd html 2.0 strict level 1//", "-//ietf//dtd html 2.0 strict level 2//", "-//ietf//dtd html 2.0 strict//", "-//ietf//dtd html 2.0//",
    "-//ietf//dtd html 2.1e//", "-//ietf//dtd html 3.0//", "-//ietf//dtd html 3.2 final//", "-//ietf//dtd html 3.2//", "-//ietf//dtd html 3//",
    "-//ietf//dtd html level 0//", "-//ietf//dtd html level 1//", "-//ietf//dtd html level 2//", "-//ietf//dtd html level 3//",
    "-//ietf//dtd html strict level 0//", "-//ietf//dtd html strict level 1//", "-//ietf//dtd html strict level 2//",
    "-//ietf//dtd html strict level 3//", "-//ietf//dtd html strict//", "-//ietf//dtd html//", "-//metrius//dtd metrius presentational//",
    "-//microsoft//dtd internet explorer 2.0 html strict//", "-//microsoft//dtd internet explorer 2.0 html//",
    "-//microsoft//dtd internet explorer 2.0 tables//", "-//microsoft//dtd internet explorer 3.0 html strict//",
    "-//microsoft//dtd internet explorer 3.0 html//", "-//microsoft//dtd internet explorer 3.0 tables//",
    "-//netscape comm. corp.//dtd html//", "-//netscape comm. corp.//dtd strict html//", "-//o'reilly and associates//dtd html 2.0//",
    "-//o'reilly and associates//dtd html extended 1.0//", "-//o'reilly and associates//dtd html extended relaxed 1.0//",
    "-//sq//dtd html 2.0 hotmetal + extensions//", "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
    "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//", "-//spyglass//dtd html 2.0 extended//",
    "-//sun microsystems corp.//dtd hotjava html//", "-//sun microsystems corp.//dtd hotjava strict html//",
    "-//w3c//dtd html 3 1995-03-24//", "-//w3c//dtd html 3.2 draft//", "-//w3c//dtd html 3.2 final//", "-//w3c//dtd html 3.2//",
    "-//w3c//dtd html 3.2s draft//", "-//w3c//dtd html 4.0 frameset//", "-//w3c//dtd html 4.0 transitional//",
    "-//w3c//dtd html experimental 19960712//", "-//w3c//dtd html experimental 970421//", "-//w3c//dtd w3 html//",
    "-//w3o//dtd w3 html 3.0//", "-//webtechs//dtd mozilla html 2.0//", "-//webtechs//dtd mozilla html//",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doctype_is_read_in_every_state() {
        let read = |source: &str, closed: bool| {
            let d = Doctype::read(source, closed);
            (d.name.unwrap_or("-".into()), d.public.unwrap_or("-".into()), d.system.unwrap_or("-".into()), d.force_quirks)
        };
        let is = |name: &str, public: &str, system: &str, quirks: bool| (name.to_string(), public.to_string(), system.to_string(), quirks);
        assert_eq!(read(" HTML ", true), is("html", "-", "-", false));
        assert_eq!(read("html", true), is("html", "-", "-", false));
        assert_eq!(read("", true), is("-", "-", "-", true));
        assert_eq!(read(" html", false), is("html", "-", "-", true));
        assert_eq!(read(" html PUBLIC \"a\" 'b' c", true), is("html", "a", "b", false));
        assert_eq!(read(" html PUBLIC \"a\"'b", true), is("html", "a", "b", true));
        assert_eq!(read(" html public 'a", true), is("html", "a", "-", true));
        assert_eq!(read(" html public", true), is("html", "-", "-", true));
        assert_eq!(read(" html public 'a' x", true), is("html", "a", "-", true));
        assert_eq!(read(" html SYSTEM 'about:legacy-compat'", true), is("html", "-", "about:legacy-compat", false));
        assert_eq!(read(" html system x", true), is("html", "-", "-", true));
        assert_eq!(read(" html é", true), is("html", "-", "-", true));
        assert_eq!(read(" html system 'a' x", false), is("html", "-", "a", false));
        assert_eq!(read(" html system 'a'", false), is("html", "-", "a", true));
    }

    #[test]
    fn a_mode_is_its_doctypes() {
        for (source, mode) in [
            (" html", Mode::NoQuirks),
            (" xhtml", Mode::Quirks),
            (" html public '-//W3C//DTD HTML 4.01 Transitional//EN'", Mode::Quirks),
            (" html public '-//W3C//DTD HTML 4.01 Transitional//EN' ''", Mode::Quirks),
            (" html public '-//W3C//DTD HTML 4.01 Transitional//EN' 'x'", Mode::LimitedQuirks),
            (" html public '-//W3C//DTD XHTML 1.0 Transitional//EN'", Mode::LimitedQuirks),
            (" html public '-//W3C//DTD HTML 4.01//EN'", Mode::NoQuirks),
            (" html public '-//W3C//DTD HTML 3.2//EN' 'x'", Mode::Quirks),
            (" html system 'http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd'", Mode::Quirks),
        ] {
            assert_eq!(Doctype::read(source, true).mode(), mode, "{source}");
        }
    }
}

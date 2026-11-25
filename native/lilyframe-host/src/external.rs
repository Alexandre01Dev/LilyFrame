//! What a page may have the system open outside the app: a web page in the system's browser, a mail in its mail client
//! (`window.open`, a link with a target, `location` set to another site). Only `http:`, `https:` and `mailto:`
//! addresses are handed over, checked here before any process starts: never `file:` (a document or a program on this
//! machine), `javascript:`, `data:`, an application's protocol (`ms-settings:`, `search-ms:`, `vscode:`...), a share or
//! a program's path. Shared by every host (the JS bridge also asks for a gesture first: `window.open` on one only).

/// The longest address handed to the system.
const MAX_LENGTH: usize = 2048;

/// The address as the system is given it when a page may open it outside the app; None when it may not.
pub fn allowed(url: &str) -> Option<&str> {
    if url.is_empty() || url.len() > MAX_LENGTH {
        return None;
    }
    // An address as the URL parser writes it: printable ASCII, no space, no quote or shell character a command line or
    // the system's opener could read otherwise.
    if !url.bytes().all(|b| (0x21..0x7F).contains(&b) && !matches!(b, b'"' | b'\'' | b'<' | b'>' | b'`' | b'\\' | b'^' | b'|' | b'{' | b'}')) {
        return None;
    }
    let colon = url.find(':')?;
    let scheme = &url[..colon];
    let rest = &url[colon + 1..];
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => {
            // A host after //, and no user name before it (https://bank.example@evil.example reads as the bank's).
            let authority = rest.strip_prefix("//")?.split(['/', '?', '#']).next()?;
            (!authority.is_empty() && !authority.contains('@') && !authority.starts_with(':')).then_some(url)
        }
        // A mail address (mailto:someone@example.com, with a subject...), never asking the mail client to attach a file
        // (some honour attach= or attachment=: a file of this machine sent away).
        "mailto" => mail_allowed(rest).then_some(url),
        _ => None,
    }
}

/// A mail as a page may hand it to the mail client (RFC 6068): an address, then only the fields of a message, `to`,
/// `cc`, `bcc`, `subject` and `body`, each name decoded as far as it goes (a name still holding a `%` is none of them).
/// Once decoded, the address holds no `?`, `&`, `;` or `=` and no value hides another field after a `?`, `&` or `;`
/// whose name, read past what a client may clean from it, starts with `attach`: a client that decodes the whole address
/// before cutting it, or cleans the names, finds no attachment to add either (the audit's N3: `%2561ttach`,
/// `a@b.c%3Fattach=`, `subject=x%26attach%3D`, `%20attach`, a zero width space before it, `a@b.c;attach=`; N3-bis:
/// after a decoded `&`, a zero width space, a `+`, a byte order mark, or an escape repeated past what is decoded).
fn mail_allowed(rest: &str) -> bool {
    if rest.is_empty() || rest.starts_with('/') {
        return false;
    }
    let (address, query) = rest.split_once('?').map_or((rest, None), |(a, q)| (a, Some(q)));
    if fully_decoded(address).is_none_or(|a| a.contains(['?', '&', ';', '='])) {
        return false;
    }
    let Some(query) = query else { return true };
    query.split('&').all(|field| {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        let (Some(name), Some(value)) = (fully_decoded(name), fully_decoded(value)) else { return false };
        let known = !name.contains('%') && matches!(name.to_ascii_lowercase().as_str(), "to" | "cc" | "bcc" | "subject" | "body");
        known && !hides_attachment(&value)
    })
}

/// Whether a decoded value holds another field named `attach...` after a `?`, `&` or `;`, its name read without what a
/// client may clean from one: spaces and controls, `+` (a space in a form's encoding), the characters a text shows
/// nothing of (`title_ignorable`, and the joiners).
fn hides_attachment(value: &str) -> bool {
    let cleaned = |c: char| c.is_whitespace() || c.is_control() || c == '+' || matches!(c, '\u{200C}' | '\u{200D}') || crate::app_window::title_ignorable(c);
    value.char_indices().any(|(i, c)| {
        matches!(c, '?' | '&' | ';') && {
            let name: String = value[i + c.len_utf8()..].chars().filter(|&c| !cleaned(c)).take(6).collect();
            name.eq_ignore_ascii_case("attach")
        }
    })
}

/// `percent_decoded` again until nothing changes: `%2561` is `%61`, then `a`. None when it still changes after
/// `MAX_DECODINGS` rounds (an escape repeated past them hides what a client decoding further would read).
fn fully_decoded(text: &str) -> Option<String> {
    const MAX_DECODINGS: usize = 8;
    let mut text = text.to_owned();
    for _ in 0..MAX_DECODINGS {
        let next = percent_decoded(&text);
        if next == text {
            return Some(text);
        }
        text = next;
    }
    None
}

/// `%XX` escapes decoded (an invalid one left as written), as a mail client reads a parameter's name.
fn percent_decoded(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Has the system open an address a page may open (`allowed`): the default browser or mail client. Err when it may not
/// or the system could not.
pub fn open(url: &str) -> Result<(), String> {
    let Some(url) = allowed(url) else {
        return Err(format!("not opened outside the app (only http, https and mailto): {url}"));
    };
    open_with_system(url)
}

/// Windows: ShellExecuteW's open verb with the address alone (no command line for another program to read: explorer.exe
/// took a comma as a separator of its own switches).
#[cfg(windows)]
fn open_with_system(url: &str) -> Result<(), String> {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(hwnd: *mut std::ffi::c_void, operation: *const u16, file: *const u16, parameters: *const u16, directory: *const u16, show: i32) -> isize;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(url));
    const SW_SHOWNORMAL: i32 = 1;
    // SAFETY: NUL-terminated wide strings living through the call; no window, parameters or folder.
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    // ShellExecuteW: greater than 32 on success.
    if result > 32 { Ok(()) } else { Err(format!("ShellExecuteW: {result}")) }
}

/// macOS and Linux: open or xdg-open with the address as its one argument (no shell).
#[cfg(not(windows))]
fn open_with_system(url: &str) -> Result<(), String> {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(url).spawn().map(|_| ()).map_err(|e| format!("{opener}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn web_pages_and_mail_addresses_are_opened() {
        for url in [
            "https://code.visualstudio.com/docs",
            "http://localhost:8080/a?b=c#d",
            "HTTPS://Example.com/",
            "mailto:someone@example.com",
            "mailto:a@b.c?subject=Hello%20there",
            "mailto:a@b.c?cc=d@e.f&bcc=g@h.i&subject=Re%3A%20the%20attachment&body=See%20attached.",
            "mailto:?to=a@b.c&subject=x",
            // A percent sign written as one, a question and answer, an attachment named in a sentence.
            "mailto:a@b.c?subject=100%25%20sure",
            "mailto:a@b.c?subject=Q%26A&body=Attached%3A%20nothing",
            // A comma is an address's (ShellExecuteW reads no switch in it).
            "https://maps.example.com/@48.85,2.35,12z",
        ] {
            assert_eq!(allowed(url), Some(url), "{url}");
        }
    }

    /// One test for each kind of address refused, so a failure names it.
    macro_rules! refused {
        ($($name:ident: $url:expr;)*) => {
            $(
                #[test]
                fn $name() {
                    assert_eq!(allowed($url), None, "{}", $url);
                }
            )*
        };
    }

    refused! {
        a_file_on_this_machine_is_refused: "file:///C:/Windows/System32/calc.exe";
        a_file_share_is_refused: "file://server/share/setup.exe";
        javascript_is_refused: "javascript:alert(document.cookie)";
        a_data_address_is_refused: "data:text/html,<script>alert(1)</script>";
        vbscript_is_refused: "vbscript:msgbox(1)";
        the_settings_protocol_is_refused: "ms-settings:privacy-microphone";
        the_search_protocol_is_refused: "search-ms:query=x&crumb=location:\\\\server\\share";
        the_diagnostic_tool_protocol_is_refused: "ms-msdt:/id PCWDiagnostic";
        an_applications_protocol_is_refused: "vscode://file/C:/project";
        another_applications_protocol_is_refused: "steam://run/1";
        a_browsers_internal_page_is_refused: "edge://settings";
        about_is_refused: "about:blank";
        a_blob_is_refused: "blob:https://example.com/1234";
        ftp_is_refused: "ftp://example.com/file";
        a_share_path_is_refused: "\\\\server\\share\\run.exe";
        a_programs_path_is_refused: "C:\\Windows\\System32\\cmd.exe";
        a_programs_path_with_slashes_is_refused: "C:/Windows/System32/cmd.exe";
        a_bare_program_is_refused: "calc.exe";
        a_relative_address_is_refused: "page.html";
        http_without_a_host_is_refused: "http:calc.exe";
        https_with_an_empty_host_is_refused: "https:///path";
        a_user_name_before_the_host_is_refused: "https://bank.example.com@evil.example/login";
        a_space_is_refused: "https://example.com/a b";
        a_quote_is_refused: "https://example.com/\"&calc";
        a_new_line_is_refused: "https://example.com/\nfile:///C:/x";
        a_non_ascii_address_is_refused: "https://exämple.com/";
        an_empty_mail_is_refused: "mailto:";
        a_mail_attaching_a_file_is_refused: "mailto:a@b.c?subject=x&attach=C:/Users/me/secret.txt";
        a_mail_attaching_a_file_first_is_refused: "mailto:a@b.c?ATTACHMENT=file:///C:/secret.txt";
        a_mail_attaching_a_file_by_escapes_is_refused: "mailto:a@b.c?%61ttach=C:/secret.txt";
        a_mail_attaching_a_file_by_upper_escapes_is_refused: "mailto:a@b.c?subject=x&AT%54ACH=C:/secret.txt";
        a_mail_attaching_by_a_double_escape_is_refused: "mailto:a@b.c?%2561ttach=C:/secret.txt";
        a_mail_attaching_through_an_escaped_question_mark_is_refused: "mailto:a@b.c%3Fattach=C:/secret.txt";
        a_mail_attaching_inside_a_subject_is_refused: "mailto:a@b.c?subject=x%26attach%3DC:/secret.txt";
        a_mail_attaching_after_a_space_is_refused: "mailto:a@b.c?%20attach=C:/secret.txt";
        a_mail_attaching_after_a_zero_width_space_is_refused: "mailto:a@b.c?%E2%80%8Battach=C:/secret.txt";
        a_mail_attaching_after_a_semicolon_is_refused: "mailto:a@b.c;attach=C:/secret.txt";
        // A value escaped twice: one decoding shows no field, a client decoding again finds one (the audit's mutant E3).
        a_mail_attaching_inside_a_doubly_escaped_subject_is_refused: "mailto:a@b.c?subject=x%2526attach%253DC:/secret.txt";
        // After an escaped & in a value, what a client may clean from the name before it (the audit's N3-bis).
        a_mail_attaching_after_an_ampersand_and_a_zero_width_space_is_refused: "mailto:a@b.c?subject=x%26%E2%80%8Battach%3DC:/secret.txt";
        a_mail_attaching_after_an_ampersand_and_a_plus_is_refused: "mailto:a@b.c?subject=x%26+attach%3DC:/secret.txt";
        a_mail_attaching_after_an_ampersand_and_a_byte_order_mark_is_refused: "mailto:a@b.c?subject=x%26%EF%BB%BFattach%3DC:/secret.txt";
        a_mail_attaching_with_a_zero_width_space_inside_the_name_is_refused: "mailto:a@b.c?body=x%26at%E2%80%8Btach%3DC:/secret.txt";
        a_mail_escaped_past_what_is_decoded_is_refused: "mailto:a@b.c?subject=x%25252525252525252526attach%3DC:/secret.txt";
        an_address_escaped_past_what_is_decoded_is_refused: "mailto:a@b.c%25252525252525252526attach=C:/secret.txt";
        a_mail_with_another_field_is_refused: "mailto:a@b.c?x-command=run";
        an_overlong_address_is_refused: &format!("https://example.com/{}", "a".repeat(3000));
    }
}

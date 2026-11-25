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
        "mailto" => {
            // Each parameter's name as the mail client decodes it (%61ttach= is attach=).
            let attaches = rest.split(['?', '&']).skip(1).any(|p| percent_decoded(p.split('=').next().unwrap_or("")).to_ascii_lowercase().starts_with("attach"));
            (!rest.is_empty() && !rest.starts_with('/') && !attaches).then_some(url)
        }
        _ => None,
    }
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
        an_overlong_address_is_refused: &format!("https://example.com/{}", "a".repeat(3000));
    }
}

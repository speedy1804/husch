//! Websuche im Standardbrowser mit der Suchmaschine, die dort eingestellt ist.
//! Husch uebergibt dem Browser nur den Text und fragt selbst nichts im Internet ab.
use windows::Win32::UI::Shell::*;
use windows::core::{PWSTR, w};

/// Programmdatei des Standardbrowsers
pub fn browser() -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), Some(PWSTR(buf.as_mut_ptr())), &mut len).ok().ok()?;
    }
    let end = buf.iter().position(|c| *c == 0)?;
    String::from_utf16(&buf[..end]).ok()
}

/// Startangaben fuer eine Suche. `None`, wenn wir den Browser nicht kennen.
pub fn args(exe: &str, text: &str) -> Option<String> {
    let name = exe.rsplit('\\').next()?.to_lowercase();
    match name.strip_suffix(".exe")? {
        // Alles hinter --single-argument gilt als ein Text, darin kann also keine weitere Angabe stecken.
        "chrome" | "msedge" | "brave" | "vivaldi" | "chromium" => Some(format!("--single-argument ? {text}")),
        "firefox" | "zen" | "librewolf" | "waterfox" | "floorp" => Some(format!("-search {}", quoted(text))),
        _ => None,
    }
}

/// Ein Text als genau eine Startangabe, nach den Regeln von Windows
fn quoted(s: &str) -> String {
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in s.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_browsers() {
        let a = |e: &str| args(e, r#"a "b" --x"#);
        assert_eq!(a(r"C:\P F\Helium\chrome.exe").unwrap(), r#"--single-argument ? a "b" --x"#);
        assert_eq!(a(r"C:\zen\ZEN.EXE").unwrap(), r#"-search "a \"b\" --x""#);
        assert!(a(r"C:\x\other.exe").is_none() && a("").is_none());
    }
    #[test]
    fn stays_one_argument() {
        for s in [r"a", r"C:\x y\", r#"\"#, r#"" -profile x"#, r#"a\" b"#, r#"\\""#, "ä & ö | %PATH%"] {
            let line: Vec<u16> = format!("x {}", quoted(s)).encode_utf16().chain([0]).collect();
            let back = unsafe {
                let mut n = 0;
                let v = CommandLineToArgvW(windows::core::PCWSTR(line.as_ptr()), &mut n);
                assert_eq!(n, 2, "{s}");
                (*v.add(1)).to_string().unwrap()
            };
            assert_eq!(back, s);
        }
    }
    #[test]
    fn finds_default_browser() {
        assert!(browser().is_some_and(|b| b.to_lowercase().ends_with(".exe")));
    }
}

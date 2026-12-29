//! Shortcuts the user sets themselves: one key combination, one typed action. Nothing here runs a command line:
//! an action is an app, a line the search understands, a link or a path, or one of our own panels.
//! All of it is plain data and rules, so it can be tested without Windows.
use serde::{Deserialize, Serialize};

pub const WIN: u8 = 1;
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;
pub const SHIFT: u8 = 8;

/// More than this many are not read: the hook looks at every key press.
pub const MAX: usize = 100;

/// Modifiers (`WIN`, `CTRL`, `ALT`, `SHIFT`) and one key, as a Windows virtual-key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub mods: u8,
    pub vk: u16,
}

/// Keys with a name. Letters, digits and F1–F24 are worked out.
const NAMED: &[(&str, u16)] = &[
    ("Space", 0x20),
    ("Enter", 0x0D),
    ("Tab", 0x09),
    ("Esc", 0x1B),
    ("Backspace", 0x08),
    ("Delete", 0x2E),
    ("Insert", 0x2D),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("PrintScreen", 0x2C),
    (";", 0xBA),
    ("=", 0xBB),
    (",", 0xBC),
    ("-", 0xBD),
    (".", 0xBE),
    ("/", 0xBF),
    ("`", 0xC0),
    ("[", 0xDB),
    ("\\", 0xDC),
    ("]", 0xDD),
    ("'", 0xDE),
    ("VolumeMute", 0xAD),
    ("VolumeDown", 0xAE),
    ("VolumeUp", 0xAF),
    ("MediaNext", 0xB0),
    ("MediaPrevious", 0xB1),
    ("MediaPlay", 0xB3),
];

fn key_name(vk: u16) -> Option<String> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk as u32)?.to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => NAMED.iter().find(|n| n.1 == vk)?.0.to_string(),
    })
}

fn key_code(name: &str) -> Option<u16> {
    let n = name.trim();
    let mut chars = n.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let u = c.to_ascii_uppercase();
        if u.is_ascii_uppercase() || u.is_ascii_digit() {
            return Some(u as u16);
        }
    }
    let l = n.to_ascii_lowercase();
    if let Some(d) = l.strip_prefix("num").and_then(|d| d.parse::<u16>().ok()).filter(|d| *d <= 9) {
        return Some(0x60 + d);
    }
    if let Some(f) = l.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()).filter(|d| (1..=24).contains(d)) {
        return Some(0x6F + f);
    }
    match l.as_str() {
        "plus" => return Some(0xBB),
        "esc" | "escape" => return Some(0x1B),
        "del" => return Some(0x2E),
        "ins" => return Some(0x2D),
        "pgup" => return Some(0x21),
        "pgdn" => return Some(0x22),
        "return" => return Some(0x0D),
        _ => {}
    }
    NAMED.iter().find(|k| k.0.eq_ignore_ascii_case(n)).map(|k| k.1)
}

impl Chord {
    /// `Alt+1`, `ctrl + alt + y`, `Win+Shift+Q`. Exactly one key besides the modifiers.
    pub fn parse(text: &str) -> Option<Chord> {
        let mut mods = 0u8;
        let mut key = None;
        let parts: Vec<&str> = text.split('+').collect();
        // `Alt++` is Alt and the plus key.
        let mut i = 0;
        while i < parts.len() {
            let p = parts[i].trim();
            i += 1;
            if p.is_empty() {
                if i == parts.len() - 1 && parts[i].trim().is_empty() && key.is_none() {
                    key = Some(0xBB);
                    i += 1;
                    continue;
                }
                if i == parts.len() {
                    continue;
                }
                return None;
            }
            let bit = match p.to_ascii_lowercase().as_str() {
                "win" | "windows" | "super" | "meta" => WIN,
                "ctrl" | "control" => CTRL,
                "alt" => ALT,
                "shift" => SHIFT,
                _ => 0,
            };
            if bit != 0 {
                if mods & bit != 0 || key.is_some() {
                    return None;
                }
                mods |= bit;
            } else if key.replace(key_code(p)?).is_some() {
                return None;
            }
        }
        Some(Chord { mods, vk: key? })
    }
    /// The name of the key combination: `Win+Ctrl+Alt+Shift+Key`. None for a key without a name here.
    pub fn text(&self) -> Option<String> {
        let mut s = String::new();
        for (bit, name) in [(WIN, "Win"), (CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift")] {
            if self.mods & bit != 0 {
                s += name;
                s.push('+');
            }
        }
        Some(s + &key_name(self.vk)?)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Open an app, or go to its window.
    App,
    /// What would be typed in Start, with Enter.
    #[default]
    Command,
    /// A link (http or https), a file or a folder.
    Open,
    /// One of our panels.
    Panel,
}
impl Kind {
    pub const ALL: [Kind; 4] = [Kind::App, Kind::Command, Kind::Open, Kind::Panel];
    pub fn label(self) -> &'static str {
        match self {
            Kind::App => "App",
            Kind::Command => "Command",
            Kind::Open => "Link or file",
            Kind::Panel => "Panel",
        }
    }
}

/// The panels a shortcut can open: the name it is stored under, and what it is called.
pub const PANELS: &[(&str, &str)] = &[
    ("start", "Start and search"),
    ("clips", "What was copied"),
    ("quick", "Quick settings"),
    ("sound", "Sound"),
    ("notifications", "Notifications"),
    ("switcher", "Switch windows"),
    ("settings", "Settings"),
];
pub fn panel_name(id: &str) -> Option<&'static str> {
    PANELS.iter().find(|p| p.0 == id).map(|p| p.1)
}

/// One `[[shortcut]]` of `config.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    /// `Alt+1`
    pub keys: String,
    pub kind: Kind,
    /// The app (its id, or the path of an .exe), the line, the link or path, or the name of the panel.
    pub target: String,
    pub enabled: bool,
}
impl Default for Shortcut {
    fn default() -> Self {
        Self { keys: String::new(), kind: Kind::Command, target: String::new(), enabled: true }
    }
}

/// Reads the `shortcut` tables, skipping what cannot be read.
pub fn read(t: &toml::Table) -> Vec<Shortcut> {
    let Some(a) = t.get("shortcut").and_then(|v| v.as_array()) else { return vec![] };
    a.iter().filter_map(|v| v.clone().try_into::<Shortcut>().ok()).take(MAX).collect()
}

const REASON_MODS: &str = "Use Win, Alt, Ctrl+Alt or Ctrl+Shift with a key: Ctrl or Shift alone would break typing and copying";

/// Why this combination can never be a shortcut of ours.
pub fn refusal(c: Chord) -> Option<&'static str> {
    let Chord { mods: m, vk: k } = c;
    if m == 0 || m & (WIN | ALT) == 0 && m & (CTRL | SHIFT) != CTRL | SHIFT {
        return Some(REASON_MODS);
    }
    Some(match k {
        0x2E if m & (CTRL | ALT) == CTRL | ALT => "Windows keeps Ctrl+Alt+Delete for itself",
        0x4C if m == WIN => "Windows keeps Win+L to lock the PC",
        0x42 if m == WIN | CTRL | SHIFT => "Windows keeps Win+Ctrl+Shift+B to restart the screen driver",
        0x20 if m & WIN != 0 && m & ALT == 0 => "Win+Space changes the typing language",
        _ => return None,
    })
}

/// What this combination already does for somebody else. The user may still choose it after being told.
pub fn warnings(c: Chord) -> Vec<&'static str> {
    let Chord { mods: m, vk: k } = c;
    let mut v = vec![];
    let alt = m & !SHIFT == ALT;
    let win = m == WIN;
    match k {
        0x31..=0x39 if m & !SHIFT == WIN => v.push("Smooth uses this to open the apps on the bar"),
        0x41 | 0x42 | 0x4E | 0x53 | 0x51 if win => v.push("Smooth uses this: quick settings, tray, notifications or search"),
        0x56 if win => v.push("Smooth uses Win+V for what was copied"),
        0x56 if m == WIN | CTRL => v.push("Smooth uses this for the volume of each app"),
        0x09 if alt => v.push("Smooth uses Alt+Tab to switch windows"),
        0xAD..=0xAF => v.push("Smooth uses the volume keys"),
        _ => {}
    }
    match k {
        0x44 | 0x45 | 0x47 | 0x49 | 0x4D | 0x50 | 0x52 | 0x26 | 0x28 if win => v.push("Windows has this shortcut, and Smooth carries it out in its place"),
        0x53 if m == WIN | SHIFT => v.push("Windows has this shortcut, and Smooth carries it out in its place"),
        0x09 | 0x58 | 0x48 | 0x54 | 0x4B | 0x43 | 0x4F | 0x55 | 0x57 | 0x5A | 0x46 | 0x4A if win => v.push("Windows uses this shortcut; Smooth may not be able to take it"),
        0x44 | 0x25 | 0x27 | 0x73 if m == WIN | CTRL => v.push("Windows uses this shortcut for virtual desktops"),
        _ => {}
    }
    let app = match k {
        0x73 | 0x1B | 0x0D | 0x20 | 0x25 | 0x27 | 0x44 if m == ALT => true,
        0x1B if m == CTRL | SHIFT => true,
        0x54 | 0x4E | 0x57 | 0x50 | 0x49 | 0x4A | 0x2E if m == CTRL | SHIFT => true,
        _ => false,
    };
    if app {
        v.push("Many programs use this key");
    }
    v
}

/// The shortcut that already has these keys, other than `me`.
pub fn taken(list: &[Shortcut], me: Option<usize>, c: Chord) -> Option<usize> {
    list.iter().enumerate().position(|(i, s)| Some(i) != me && Chord::parse(&s.keys) == Some(c))
}

/// Files that run something, or that Windows opens by running something. A shortcut of the kind "open" never
/// starts them: what a program is for is the kind "app".
const PROGRAMS: &[&str] = &[
    "wsb",
    "rdp",
    "search-ms",
    "xbap",
    "jnlp",
    "vsto",
    "vsix",
    "msh",
    "msh1",
    "msh2",
    "mshxml",
    "msh1xml",
    "msh2xml",
    "ps2",
    "ps2xml",
    "psc1",
    "psc2",
    "sct",
    "iqy",
    "oqy",
    "rqy",
    "dqy",
    "msu",
    "accdr",
    "accde",
    "one",
    "cdxml",
    "pssc",
    "exe",
    "com",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "ps1xml",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "wsc",
    "msi",
    "msp",
    "mst",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "appinstaller",
    "application",
    "scr",
    "hta",
    "cpl",
    "msc",
    "reg",
    "inf",
    "lnk",
    "url",
    "pif",
    "dll",
    "ocx",
    "sys",
    "jar",
    "appref-ms",
    "settingcontent-ms",
    "library-ms",
    "searchconnector-ms",
    "chm",
    "hlp",
    "iso",
    "img",
    "vhd",
    "vhdx",
    "xll",
    "wll",
    "xlam",
    "docm",
    "dotm",
    "xlsm",
    "xltm",
    "pptm",
    "potm",
    "ppam",
    "ppsm",
    "sldm",
    "gadget",
    "diagcab",
    "diagpkg",
    "scf",
    "theme",
    "themepack",
    "mht",
    "mhtml",
    "ade",
    "adp",
    "mda",
    "mdb",
    "mde",
    "mdz",
    "slk",
    "ws",
    "vb",
    "rgs",
    "shb",
    "shs",
    "job",
    "bas",
    "py",
    "pyw",
    "website",
];

/// `C:\` or `C:/`: a path that starts on a drive.
pub fn has_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}
/// The ids of installed apps that look like paths but are none: `{GUID}\cmd.exe` from Windows and
/// `steam://rungameid/440`. They are only looked up among the installed apps, never on the disk.
pub fn is_app_id(s: &str) -> bool {
    if let Some(game) = s.strip_prefix("steam://rungameid/") {
        return !game.is_empty() && game.bytes().all(|c| c.is_ascii_digit());
    }
    let Some((folder, rest)) = s.strip_prefix('{').and_then(|s| s.split_once("}\\")) else { return false };
    folder.len() == 36 && folder.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') && !rest.contains(':') && rest.split(['\\', '/']).all(|part| !part.is_empty() && part != "..")
}
fn plain(s: &str) -> bool {
    s.len() <= 2048 && !s.chars().any(|c| c.is_control())
}
/// The extension of the file at the end of a path. Windows ignores dots and spaces at the end of a name, so do we.
fn extension(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).trim_end_matches(['.', ' ']);
    name.rsplit_once('.').map(|e| e.1.trim().to_ascii_lowercase()).unwrap_or_default()
}
/// A path to a network share or a device (`\\host\share`, `\\?\C:\`), which can reach out to another machine.
fn is_network(path: &str) -> bool {
    let p = path.replace('/', "\\");
    p.starts_with("\\\\")
}
/// A colon after the drive letter: an alternate data stream (`a.exe::$DATA`) or another way to name a file.
fn has_stream(path: &str) -> bool {
    path.char_indices().any(|(i, c)| c == ':' && i != 1)
}
pub fn is_web(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}
fn has_scheme(s: &str) -> bool {
    // `C:\` is a drive; `javascript:` or `ms-settings:` is a way to run something else.
    match s.find(':') {
        Some(i) if i >= 2 => s[..i].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')),
        _ => false,
    }
}

/// What is wrong with the target, without asking the disk or Windows.
pub fn target_problem(kind: Kind, target: &str) -> Option<&'static str> {
    let t = target.trim();
    if t.is_empty() {
        return Some(match kind {
            Kind::App => "Choose an app or an .exe file",
            Kind::Command => "Write the command first",
            Kind::Open => "Write a link or a path first",
            Kind::Panel => "Choose a panel",
        });
    }
    if !plain(t) {
        return Some("This contains characters that cannot be used");
    }
    match kind {
        Kind::Command => None,
        Kind::Panel => panel_name(t).is_none().then_some("Choose a panel"),
        Kind::App => {
            let path = t.contains(['\\', '/']) || t.chars().nth(1) == Some(':');
            if t.contains('%') {
                return Some("This contains characters that cannot be used");
            }
            if is_app_id(t) {
                return None;
            }
            // A file is named by its whole path on a drive: Windows would look for a short one in other places.
            if path && !has_drive(t) && !is_network(t) && !has_stream(t) {
                return Some("Write the whole path of the .exe file, starting with its drive, such as C:/Tools/app.exe");
            }
            if path && (is_network(t) || has_stream(t)) {
                return Some("Only a file on this computer can be used");
            }
            if path && t.ends_with('.') {
                return Some("This contains characters that cannot be used");
            }
            (path && extension(t) != "exe").then_some("An app is an installed app or an .exe file")
        }
        Kind::Open => {
            if is_web(t) {
                let host = t.split_once("//").map_or("", |h| h.1);
                return (host.is_empty() || host.starts_with('/') || t.contains(char::is_whitespace)).then_some("Write a full link, such as https://example.com");
            }
            if has_scheme(t) {
                return Some("Only http and https links, or the path of a file or folder");
            }
            if is_network(t) || has_stream(t) {
                return Some("Only a file on this computer can be used");
            }
            if t.ends_with('.') || t.contains('%') {
                return Some("This contains characters that cannot be used");
            }
            // As for an app: the whole path, as Windows would look for a short one in other places.
            if !has_drive(t) {
                return Some("Write the whole path, starting with its drive, such as C:/Users/me/notes.txt");
            }
            if PROGRAMS.contains(&extension(t).as_str()) {
                return Some("Programs belong to an app shortcut, not to a link or file");
            }
            t.contains(['*', '?', '<', '>', '|']).then_some("This contains characters that cannot be used")
        }
    }
}

/// What the user typed, as it is kept: no spaces around it, no quotes (Explorer copies paths with them).
pub fn clean(kind: Kind, target: &str) -> String {
    let t = target.trim();
    match kind {
        Kind::App | Kind::Open => t.trim_matches('"').trim().to_string(),
        _ => t.to_string(),
    }
}

/// For each shortcut: the keys it listens to, or why it cannot be used. The disabled are judged as well, so that
/// switching one on does not bring a surprise.
pub fn states(list: &[Shortcut]) -> Vec<Result<Chord, &'static str>> {
    let mut seen: Vec<Option<Chord>> = vec![];
    let mut out = vec![];
    for (i, s) in list.iter().enumerate() {
        let c = Chord::parse(&s.keys);
        let r = (|| {
            if i >= MAX {
                return Err("There are too many shortcuts");
            }
            let c = c.ok_or("Smooth does not know these keys")?;
            if let Some(why) = refusal(c) {
                return Err(why);
            }
            if let Some(why) = target_problem(s.kind, &s.target) {
                return Err(why);
            }
            if seen.contains(&Some(c)) {
                return Err("The same keys are already used by another shortcut");
            }
            Ok(c)
        })();
        // A switched-off shortcut does not take the keys from one that is on.
        if s.enabled {
            seen.push(c);
        }
        out.push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(s: &str) -> Chord {
        Chord::parse(s).unwrap()
    }
    #[test]
    fn the_ids_of_installed_apps_are_not_taken_for_paths() {
        for ok in [
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe",
            r"{6D809377-6AF0-444B-8957-A3773F02200E}\Altair\AI Studio 2026.1.1\AI Studio.exe",
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\comexp.msc",
            "steam://rungameid/440",
        ] {
            assert!(target_problem(Kind::App, ok).is_none(), "{ok}");
            // Only as an app: a link or a file stays as strict as it was.
            assert!(target_problem(Kind::Open, ok).is_some(), "{ok}");
        }
        for bad in [
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\..\x.exe",
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\a.exe::$DATA",
            r"{not-a-guid}\x.exe",
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\",
            "steam://rungameid/",
            "steam://rungameid/440/x",
            "steam://install/440",
        ] {
            assert!(target_problem(Kind::App, bad).is_some(), "{bad}");
        }
    }
    #[test]
    fn keys_are_read_and_written() {
        assert_eq!(c("Alt+1"), Chord { mods: ALT, vk: 0x31 });
        assert_eq!(c(" ctrl + alt + y "), Chord { mods: CTRL | ALT, vk: 0x59 });
        assert_eq!(c("Win+Shift+Q").text().unwrap(), "Win+Shift+Q");
        assert_eq!(c("shift+ctrl+f12").text().unwrap(), "Ctrl+Shift+F12");
        assert_eq!(c("Alt+Num5").vk, 0x65);
        assert_eq!(c("Alt++"), Chord { mods: ALT, vk: 0xBB });
        assert_eq!(c("Alt+Escape").vk, 0x1B);
        for bad in ["", "Alt", "Alt+", "Alt+Ctrl", "Alt+1+2", "Alt+Alt+1", "Alt+Nope", "1+Alt", "Alt+F25", "++"] {
            assert_eq!(Chord::parse(bad), None, "{bad}");
        }
        // Every name we write is a name we read.
        for vk in 0..=255u16 {
            if let Some(n) = key_name(vk) {
                assert_eq!(key_code(&n), Some(vk), "{n}");
            }
        }
    }
    #[test]
    fn what_cannot_be_a_shortcut() {
        for bad in ["A", "Alt", "Shift+A", "Ctrl+C", "Ctrl+F5", "Ctrl+Alt+Delete", "Win+L", "Win+Space", "Win+Ctrl+Space", "Win+Ctrl+Shift+B"] {
            if let Some(ch) = Chord::parse(bad) {
                assert!(refusal(ch).is_some(), "{bad}");
            }
        }
        for good in ["Alt+1", "Ctrl+Alt+T", "Ctrl+Shift+K", "Win+Shift+Q", "Alt+Space", "Win+Alt+Space", "Win+Shift+L", "Alt+Shift+F5"] {
            assert_eq!(refusal(c(good)), None, "{good}");
        }
        assert_eq!(refusal(Chord { mods: 0, vk: 0x41 }), Some(REASON_MODS));
    }
    #[test]
    fn what_is_taken_from_somebody() {
        assert!(warnings(c("Alt+1")).is_empty());
        assert!(warnings(c("Ctrl+Alt+Y")).is_empty());
        for (keys, n) in [
            ("Win+V", 1),
            ("Win+1", 1),
            ("Win+Shift+3", 1),
            ("Win+Ctrl+V", 1),
            ("Alt+Tab", 1),
            ("Alt+Shift+Tab", 1),
            ("Win+D", 1),
            ("Win+Shift+S", 1),
            ("Win+Tab", 1),
            ("Win+X", 1),
            ("Alt+F4", 1),
            ("Ctrl+Shift+Esc", 1),
            ("Win+VolumeUp", 1),
        ] {
            assert_eq!(warnings(c(keys)).len(), n, "{keys}");
        }
        assert_eq!(warnings(c("Win+Ctrl+Left")).len(), 1);
    }
    fn s(keys: &str, kind: Kind, target: &str) -> Shortcut {
        Shortcut { keys: keys.into(), kind, target: target.into(), enabled: true }
    }
    #[test]
    fn targets() {
        assert!(target_problem(Kind::Command, "yt lo-fi").is_none());
        assert!(target_problem(Kind::Command, "   ").is_some());
        assert!(target_problem(Kind::App, "notepad").is_none());
        assert!(target_problem(Kind::App, r"C:\Tools\a.exe").is_none());
        assert!(target_problem(Kind::App, r"C:\Tools\a.bat").is_some());
        assert!(target_problem(Kind::App, r"C:\Tools\a.exe.").is_some());
        assert!(target_problem(Kind::App, r"C:\Tools\a.exe::$DATA").is_some());
        assert!(target_problem(Kind::App, r"\\host\share\a.exe").is_some());
        assert!(target_problem(Kind::App, "").is_some());
        // The whole path, on a drive, without variables.
        for bad in [r"tools\a.exe", r"..\a.exe", r"\a.exe", r"C:a.exe", r"C:\%TEMP%\a.exe", r"C:\Tools\100%.exe"] {
            assert!(target_problem(Kind::App, bad).is_some(), "{bad}");
        }
        assert!(target_problem(Kind::App, "C:/Tools/a.exe").is_none());
        assert!(target_problem(Kind::Open, r"C:\%TEMP%\a.txt").is_some());
        // A file or folder is told by its whole path as well.
        for bad in ["notes.txt", r"docs\notes.txt", r"..\notes.txt", r"\notes.txt", "C:notes.txt", "Projects"] {
            assert!(target_problem(Kind::Open, bad).is_some(), "{bad}");
        }
        assert!(target_problem(Kind::Open, "https://example.com/a%20b").is_none());
        for e in [
            "wsb",
            "rdp",
            "search-ms",
            "xbap",
            "jnlp",
            "vsto",
            "vsix",
            "msh1",
            "mshxml",
            "ps2",
            "ps2xml",
            "psc1",
            "psc2",
            "sct",
            "iqy",
            "oqy",
            "rqy",
            "dqy",
            "msu",
            "accdr",
            "accde",
            "one",
            "cdxml",
            "pssc",
        ] {
            assert!(target_problem(Kind::Open, &format!(r"C:\x\a.{e}")).is_some(), "{e}");
        }
        assert!(target_problem(Kind::Panel, "clips").is_none());
        assert!(target_problem(Kind::Panel, "nothing").is_some());
        for ok in ["https://example.com/a?b=1", "HTTP://example.com", r"C:\Users\me\notes.txt", r"D:\Projects", r"D:\", "C:/Users/me/a.txt"] {
            assert!(target_problem(Kind::Open, ok).is_none(), "{ok}");
        }
        for bad in [
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "ms-settings:display",
            "mailto:a@b.c",
            "https://",
            "https:///x",
            "https://a b",
            r"C:\x\tool.exe",
            r"C:\x\run.cmd",
            r"C:\x\s.ps1",
            "a.lnk",
            "https://a.com/\u{7}",
            "ftp://a.com",
            // Windows ignores the dots and spaces at the end, and a stream of a file is the file.
            "C:\\x\\tool.exe.",
            "C:\\x\\tool.exe. .",
            "C:\\x\\tool.exe ",
            "C:\\x\\tool.exe::$DATA",
            "C:\\x\\notes.txt:evil.exe",
            // Files that Windows opens by running something.
            "C:\\x\\a.msc",
            "C:\\x\\a.DOCM",
            "C:\\x\\a.chm",
            "C:\\x\\a.iso",
            "C:\\x\\a.settingcontent-ms",
            "C:\\x\\a.msix",
            // Another machine.
            r"\\server\share\x.pdf",
            "//server/share/x.pdf",
            r"\\?\C:\x.txt",
            r"\\.\pipe\x",
        ] {
            assert!(target_problem(Kind::Open, bad).is_some(), "{bad}");
        }
        assert_eq!(clean(Kind::Open, r#" "C:\a b\c.txt" "#), r"C:\a b\c.txt");
    }
    #[test]
    fn a_list_is_judged_one_by_one() {
        let list = vec![
            s("Alt+1", Kind::App, "code"),
            s("alt+1", Kind::Command, "yt x"),
            s("Ctrl+C", Kind::Command, "x"),
            s("Alt+2", Kind::Open, "javascript:1"),
            s("Alt+3", Kind::Panel, "clips"),
            s("nope", Kind::Command, "x"),
        ];
        let r = states(&list);
        assert_eq!(r[0], Ok(c("Alt+1")));
        assert!(r[1].is_err() && r[2].is_err() && r[3].is_err() && r[5].is_err());
        assert_eq!(r[4], Ok(c("Alt+3")));
        assert_eq!(taken(&list, Some(0), c("Alt+1")), Some(1));
        assert_eq!(taken(&list, None, c("Alt+9")), None);
    }
    #[test]
    fn the_file_is_read_whatever_is_in_it() {
        let t: toml::Table = r#"
            [[shortcut]]
            keys = "Alt+1"
            kind = "app"
            target = "code"
            [[shortcut]]
            keys = "Alt+2"
            kind = "run-anything"
            [[shortcut]]
            keys = 7
            [[shortcut]]
            keys = "Alt+3"
            enabled = false
        "#
        .parse()
        .unwrap();
        let v = read(&t);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].kind, v[0].enabled), (Kind::App, true));
        assert_eq!((v[1].kind, v[1].enabled), (Kind::Command, false));
        let mut many = String::new();
        for i in 0..MAX + 20 {
            many += &format!("[[shortcut]]\nkeys = \"Alt+F{}\"\n", i % 20 + 1);
        }
        assert_eq!(read(&many.parse().unwrap()).len(), MAX);
        assert!(read(&"shortcut = 4".parse().unwrap()).is_empty());
    }
}

//! The shortcuts of the user: which keys the hook listens for, what happens when they are pressed, and the editor
//! of the settings. An action is data: an app, a line for the search, a link or a path, or one of our panels.
//! Nothing is handed to a command line.
use crate::app::App;
use crate::state::*;
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::hotkeys::{self as hk, Chord, Kind, Shortcut};
use smooth_core::i18n::tr;
use smooth_platform::keys;
use std::path::Path;
use std::time::{Duration, Instant};

/// The installed app a shortcut means: by its id, or exactly by its name or file. Never a guess, as a shortcut
/// whose app was removed must not open another one that looks like it.
pub fn resolve_app(st: &State, t: &str) -> Option<String> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let found = st.apps.iter().find(|a| a.id == t).or_else(|| st.apps.iter().find(|a| same(&a.id, t) || same(&a.name, t) || !a.target.is_empty() && same(&a.target, t)));
    found.map(|a| a.id.clone())
}

/// For the editor only: what somebody who writes `code` or `visual studio` most likely means, that is, the app
/// by `resolve_app` or else the best match of the name.
pub fn guess_app(st: &State, t: &str) -> Option<String> {
    if let Some(id) = resolve_app(st, t) {
        return Some(id);
    }
    let t = t.trim();
    // A path to a file is that file or nothing; a name may be a part of one.
    if t.is_empty() || t.contains(['\\', '/']) {
        return None;
    }
    st.apps.iter().filter_map(|a| smooth_core::search::score(t, &a.name).map(|s| (s, a))).max_by_key(|x| x.0).map(|x| x.1.id.clone())
}

/// The windows of the program that runs from this file, on any screen. Paths are the same whatever the case or slash.
pub fn windows_of(st: &State, path: &str) -> Vec<isize> {
    let same = |a: &str| a.replace('/', "\\").eq_ignore_ascii_case(&path.replace('/', "\\"));
    st.wins.iter().filter(|w| !w.exe.is_empty() && same(&w.exe)).map(|w| w.hwnd).collect()
}

impl App {
    /// A shortcut of a program that is not among the installed apps: start it, bring it forward, or go to its next window.
    fn go_on_exe(&mut self, path: &str) {
        use smooth_core::tasks::{next_window, Next};
        let w = windows_of(&self.st, path);
        let minimized = |h: isize| self.st.wins.iter().any(|x| x.hwnd == h && x.minimized);
        match next_window(&w, self.st.active, minimized, false) {
            Next::Start | Next::Hide(_) => self.open_checked(path.to_string(), true),
            Next::Show(h) => {
                self.close(false);
                smooth_platform::wins::activate(h);
            }
        }
    }
}

/// A program named by its file, which may be looked for on the disk. The id of an installed app can end in .exe as well.
fn is_exe_path(t: &str) -> bool {
    hk::has_drive(t) && t.to_ascii_lowercase().ends_with(".exe")
}

/// Can what the search finds be done by a key? Nothing that ends the session, nothing that opens what the user did not name.
fn safe(a: &Act) -> bool {
    match a {
        Act::Session(s) => matches!(s, Session::Lock | Session::Sleep),
        Act::Url(u) => hk::is_web(u) || u.starts_with("ms-settings:") || u.starts_with("ms-screenclip:") || *u == smooth_platform::util::system("taskmgr.exe"),
        Act::Launch(_) | Act::Timer(_) | Act::Copy(_) | Act::Window(_) | Act::Open(_) | Act::Focus | Act::ColorPicker => true,
        _ => false,
    }
}

/// What the hook listens for: modifiers, key and the number of the shortcut. Only those that can be used.
pub fn chord_table(c: &smooth_core::config::Config) -> Vec<(u8, u16, u16)> {
    if !c.general.user_keys {
        return vec![];
    }
    let states = hk::states(&c.shortcut);
    states
        .iter()
        .zip(&c.shortcut)
        .enumerate()
        .filter(|(_, (_, s))| s.enabled)
        .filter_map(|(i, (s, sc))| {
            // Those that open the switcher are told apart, so that the hook can go on with them while it is open.
            let switcher = sc.kind == Kind::Panel && sc.target.trim() == "switcher";
            s.ok().map(|c| (c.mods, c.vk, i as u16 | if switcher && c.mods & hk::ALT != 0 { keys::SWITCHER } else { 0 }))
        })
        .collect()
}

impl App {
    /// The command as the search would understand it, without the guess of searching the web for it.
    pub fn command_act(&self, q: &str) -> Option<Act> {
        let web = self.st.cfg.search.engine.url(q);
        crate::search::results(&self.st, q).into_iter().find(|h| !matches!(&h.act, Act::Url(u) if *u == web) && safe(&h.act)).map(|h| h.act)
    }

    /// Keys of the user were pressed (or the test button was).
    pub fn run_shortcut(&mut self, i: usize, test: bool) {
        let Some(s) = self.st.cfg.shortcut.get(i).cloned() else { return };
        if !test && (!s.enabled || !self.st.cfg.general.user_keys) {
            return;
        }
        // What is in the file may have been written by anybody.
        if let Some(why) = hk::target_problem(s.kind, &s.target) {
            return self.say(tr("This shortcut cannot be used"), tr(why));
        }
        let at = self.keyboard();
        let target = s.target.trim();
        match s.kind {
            Kind::App => {
                if let Some(id) = resolve_app(&self.st, target) {
                    // Opens it when it is not open, brings it forward when it is, and goes on to its next window.
                    self.go_on(&id);
                } else if is_exe_path(target) {
                    // A program that is not among the installed apps: its windows are told by the file they run from.
                    self.go_on_exe(target);
                } else if self.st.apps.is_empty() {
                    // Smooth has only just started: it is done when the list is there.
                    self.early = Some((s.clone(), Instant::now()));
                } else {
                    self.say(tr("App not found"), target);
                }
            }
            Kind::Command => match self.command_act(target) {
                Some(a) => self.act(a, at),
                None => self.say(tr("Smooth does not know this command"), target),
            },
            Kind::Open => {
                if hk::is_web(target) {
                    self.act(Act::Url(target.to_string()), at);
                } else {
                    self.open_checked(target.to_string(), false);
                }
            }
            Kind::Panel => {
                use keys::Key;
                match target {
                    "start" => self.key(Key::Search),
                    "clips" => self.key(Key::Clips),
                    "quick" => self.key(Key::Quick),
                    "sound" => self.key(Key::Sound),
                    "notifications" => self.key(Key::Notifications),
                    "switcher" => self.switcher_by_key(Chord::parse(&s.keys).is_some_and(|c| c.mods & hk::ALT != 0) && !test),
                    "settings" => self.act(Act::Open(What::Settings(Page::General)), at),
                    _ => self.say(tr("This shortcut cannot be used"), target),
                }
            }
        }
    }

    /// The list of apps is there: what was pressed while it was on its way is done now.
    pub fn run_early(&mut self) {
        let Some((s, at)) = self.early.take() else { return };
        if let Some(i) = still_wanted(&self.st.cfg.shortcut, &s, at.elapsed()) {
            self.run_shortcut(i, false);
        }
    }

    /// Opens a file, a folder or a program of a shortcut. Whether it is there is asked off the interface's thread,
    /// as the drive can be slow.
    fn open_checked(&mut self, target: String, program: bool) {
        self.expect();
        self.close(false);
        let link = self.link.clone();
        let all = self.disk_targets();
        let kind = if program { Kind::App } else { Kind::Open };
        smooth_platform::util::thread("open", move || {
            if hk::target_problem(kind, &target).is_some() {
                return link.send(crate::jobs::Msg::Said(tr("Not found").into(), target));
            }
            let p = Path::new(&target);
            if if program { p.is_file() } else { p.exists() } {
                smooth_platform::util::open(&target);
            } else {
                link.send(crate::jobs::Msg::Said(tr("Not found").into(), target));
                // So that Settings shows it as unusable too.
                link.send(crate::jobs::Msg::Gone(not_there(all)));
            }
        });
    }

    /// The files and programs that the shortcuts point to.
    fn disk_targets(&self) -> Vec<String> {
        self.st.cfg.shortcut.iter().filter(|s| need_disk(s)).map(|s| s.target.trim().to_string()).collect()
    }

    /// Asks, off the interface's thread, which files and programs of the shortcuts are not there.
    pub fn look_for_targets(&self) {
        let list = self.disk_targets();
        let link = self.link.clone();
        if list.is_empty() {
            return link.send(crate::jobs::Msg::Gone(vec![]));
        }
        smooth_platform::util::thread("targets", move || link.send(crate::jobs::Msg::Gone(not_there(list))));
    }

    /// The keys that were pressed while Smooth listened for them.
    pub fn recorded(&mut self, mods: u8, vk: u16) {
        keys::record(false);
        if let Some(h) = self.st.hk.as_mut() {
            h.recording = false;
            h.confirmed = None;
            h.error = None;
        }
        // The hook may not be needed any more.
        self.take_keys();
        self.dirty |= topic::VIEW | topic::EDIT;
        if mods == 0 && vk == 0x1B {
            return;
        }
        match (Chord { mods, vk }).text() {
            Some(t) => {
                self.st.drafts.insert(Field::HotkeyKeys, TextBox::new(&t));
            }
            None => self.say(tr("This key cannot be used"), ""),
        }
    }

    /// The editor of a shortcut belongs to the settings: when they are not open, it ends, and so does listening for keys
    /// to record, which would otherwise take every key, Alt+Tab included, for the rest of its 20 seconds.
    pub fn hk_guard(&mut self) {
        if (self.st.hk.is_some() || keys::recording()) && !matches!(self.panel(), Some(What::Settings(_))) {
            self.hk_end();
        }
    }

    fn stop_recording(&mut self) {
        if keys::recording() || self.st.hk.as_ref().is_some_and(|h| h.recording) {
            keys::record(false);
            self.take_keys();
        }
        if let Some(h) = self.st.hk.as_mut() {
            h.recording = false;
        }
    }

    fn hk_begin(&mut self, at: Option<usize>) {
        self.stop_recording();
        let s = at.and_then(|i| self.st.cfg.shortcut.get(i)).cloned();
        let (keys, kind, target) = s.map_or((String::new(), Kind::App, String::new()), |s| (s.keys, s.kind, s.target));
        let panel = hk::PANELS.iter().find(|p| p.0 == target).map_or(hk::PANELS[0].0, |p| p.0);
        let shown = match kind {
            Kind::Panel => String::new(),
            // The name is friendlier than the id.
            Kind::App => resolve_app(&self.st, &target).map_or(target.clone(), |id| self.st.app_name(&id)),
            _ => target,
        };
        self.st.drafts.insert(Field::HotkeyKeys, TextBox::new(&keys));
        self.st.drafts.insert(Field::HotkeyTarget, TextBox::new(&shown));
        self.st.hk = Some(HkEdit { at, kind, panel, recording: false, confirmed: None, error: None });
        self.set_field(None);
        self.dirty |= topic::VIEW;
    }

    fn hk_end(&mut self) {
        self.stop_recording();
        self.st.hk = None;
        self.st.drafts.remove(&Field::HotkeyKeys);
        self.st.drafts.remove(&Field::HotkeyTarget);
        self.set_field(None);
        self.dirty |= topic::VIEW;
    }

    fn hk_fail(&mut self, text: String) {
        if let Some(h) = self.st.hk.as_mut() {
            h.error = Some(text);
        }
        self.dirty |= topic::VIEW;
    }

    /// Something was done in the editor of the shortcuts.
    pub fn hotkey(&mut self, a: Hk) {
        match a {
            Hk::New => self.hk_begin(None),
            Hk::Edit(i) => self.hk_begin(Some(i)),
            Hk::Delete(i) => {
                if self.st.hk.is_some() {
                    self.hk_end();
                }
                self.set(|c| {
                    if i < c.shortcut.len() {
                        c.shortcut.remove(i);
                    }
                });
            }
            Hk::Toggle(i) => self.set(|c| {
                if let Some(s) = c.shortcut.get_mut(i) {
                    s.enabled ^= true;
                }
            }),
            Hk::Test(i) => self.run_shortcut(i, true),
            Hk::Record => {
                if keys::recording() {
                    return self.stop_recording();
                }
                if self.run.trial {
                    return self.say(tr("Keys cannot be recorded here"), tr("This copy was started with --try and takes no keys. Write them instead, such as Alt+1."));
                }
                self.set_field(None);
                if let Some(h) = self.st.hk.as_mut() {
                    h.recording = true;
                    h.confirmed = None;
                    h.error = None;
                }
                keys::record(true);
                self.take_keys();
                self.dirty |= topic::VIEW;
            }
            Hk::Kind(k) => {
                if let Some(h) = self.st.hk.as_mut() {
                    h.kind = k;
                    h.confirmed = None;
                    h.error = None;
                }
                self.dirty |= topic::VIEW;
            }
            Hk::Panel(p) => {
                if let Some(h) = self.st.hk.as_mut() {
                    h.panel = p;
                    h.confirmed = None;
                    h.error = None;
                }
                self.dirty |= topic::VIEW;
            }
            Hk::Cancel => self.hk_end(),
            Hk::Save => self.hk_save(),
        }
    }

    fn hk_save(&mut self) {
        let Some(e) = self.st.hk.clone() else { return };
        let text = self.st.draft(Field::HotkeyKeys).trim().to_string();
        let Some(chord) = Chord::parse(&text) else {
            return self.hk_fail(tr("Smooth does not know these keys. Press Record, or write them like Alt+1").into());
        };
        let Some(keys_text) = chord.text() else { return self.hk_fail(tr("This key cannot be used").into()) };
        if let Some(why) = hk::refusal(chord) {
            return self.hk_fail(tr(why).into());
        }
        if let Some(j) = hk::taken(&self.st.cfg.shortcut, e.at, chord) {
            let other = &self.st.cfg.shortcut[j];
            return self.hk_fail(format!("{} {}", tr("These keys already belong to another shortcut:"), shortcut_what(&self.st, other)));
        }
        let Some(target) = typed_target(&self.st, &e) else {
            return self.hk_fail(tr("No installed app has this name. Write the name of an app, or the path of an .exe file").into());
        };
        if let Some(why) = hk::target_problem(e.kind, &target) {
            return self.hk_fail(tr(why).into());
        }
        let now = Shortcut { keys: keys_text.clone(), kind: e.kind, target, enabled: e.at.and_then(|i| self.st.cfg.shortcut.get(i)).is_none_or(|s| s.enabled) };
        // What the keys would take away from somebody: said once, and the second press of Save is the yes.
        let notes = hk_warnings(&self.st, &now, chord);
        let seen = format!("{keys_text}|{:?}|{}", now.kind, now.target);
        if !notes.is_empty() && e.confirmed.as_deref() != Some(seen.as_str()) {
            if let Some(h) = self.st.hk.as_mut() {
                h.confirmed = Some(seen);
                h.error = Some(tr("Check this, then press Save again to keep the shortcut anyway").into());
            }
            self.dirty |= topic::VIEW;
            return;
        }
        let at = e.at;
        self.set(move |c| match at.and_then(|i| c.shortcut.get_mut(i)) {
            Some(s) => *s = now,
            None => c.shortcut.push(now),
        });
        self.hk_end();
    }
}

/// How long after the press it is still expected that something opens.
const EARLY: Duration = Duration::from_secs(20);

/// Where the shortcut that was pressed early is now, unless it was changed or it was too long ago.
fn still_wanted(list: &[Shortcut], s: &Shortcut, ago: Duration) -> Option<usize> {
    list.iter().position(|x| x == s).filter(|_| ago < EARLY)
}

/// What the editor holds as the target: the id of an app, the line, the path, the name of a panel. None for an app that is
/// neither installed nor the path of an .exe file.
fn typed_target(st: &State, e: &HkEdit) -> Option<String> {
    let typed = st.draft(Field::HotkeyTarget).to_string();
    Some(match e.kind {
        Kind::Panel => e.panel.to_string(),
        Kind::App => {
            let t = hk::clean(Kind::App, &typed);
            // The path of a file is kept as written; a name or an id is that of an installed app.
            match guess_app(st, &t) {
                Some(id) if !hk::has_drive(&t) => id,
                // A short path goes on as well, to be told what is wrong with it.
                _ if t.contains(['\\', '/']) && t.to_ascii_lowercase().ends_with(".exe") => t,
                _ => return None,
            }
        }
        k => hk::clean(k, &typed),
    })
}

/// What the shortcut does, in words.
pub fn shortcut_what(st: &State, s: &Shortcut) -> String {
    let what = match s.kind {
        Kind::App => resolve_app(st, &s.target).filter(|_| !s.target.contains(['\\', '/'])).map_or(s.target.clone(), |id| st.app_name(&id)),
        Kind::Panel => hk::panel_name(&s.target).map_or(s.target.clone(), |n| tr(n).to_string()),
        _ => s.target.clone(),
    };
    format!("{}: {}", tr(s.kind.label()), what)
}

/// Of these paths, those that are not on the disk. Slow when the drive is, so not for the interface's thread.
fn not_there(list: Vec<String>) -> Vec<String> {
    list.into_iter().filter(|t| !Path::new(t).exists()).collect()
}

/// A shortcut that points to something on a disk.
fn need_disk(s: &Shortcut) -> bool {
    let t = s.target.trim();
    // What is not allowed is never given to the disk: a network path would make Windows connect to that machine.
    if hk::target_problem(s.kind, &s.target).is_some() {
        return false;
    }
    match s.kind {
        Kind::App => is_exe_path(t),
        Kind::Open => !t.is_empty() && !hk::is_web(t),
        _ => false,
    }
}

/// Whether what the shortcut points to is not there: an app that is not installed, a file that was not found.
/// The disk is not asked here, only what was found out on another thread (`look_for_targets`).
pub fn target_missing(st: &State, s: &Shortcut) -> Option<&'static str> {
    let t = s.target.trim();
    match s.kind {
        // A name is looked for among the installed apps; a path is a file on a disk.
        Kind::App if is_exe_path(t) => st.gone.contains(t).then_some("The app is not found"),
        Kind::App => resolve_app(st, t).is_none().then_some("The app is not found"),
        Kind::Open if need_disk(s) => st.gone.contains(t).then_some("This file or folder is not found"),
        _ => None,
    }
}

fn hk_warnings(st: &State, s: &Shortcut, chord: Chord) -> Vec<String> {
    let mut v: Vec<String> = hk::warnings(chord).into_iter().map(|w| tr(w).to_string()).collect();
    v.extend(target_warnings(st, s));
    v
}

/// What is doubtful about the target: an app or a file that is not there, a command that Smooth does not know.
fn target_warnings(st: &State, s: &Shortcut) -> Vec<String> {
    let mut v = vec![];
    if let Some(w) = target_missing(st, s) {
        v.push(tr(w).into());
    }
    if s.kind == Kind::Command {
        // Whoever writes a command is told at once if Smooth does not know it.
        let web = st.cfg.search.engine.url(s.target.trim());
        if !crate::search::results(st, s.target.trim()).iter().any(|h| !matches!(&h.act, Act::Url(u) if *u == web) && safe(&h.act)) {
            v.push(tr("Smooth does not know this command").into());
        }
    }
    v
}

/// The lines under the editor.
pub fn hk_notes(st: &State, e: &HkEdit) -> Vec<String> {
    let mut v = vec![];
    let text = st.draft(Field::HotkeyKeys).trim();
    if !text.is_empty() {
        match Chord::parse(text) {
            None => v.push(tr("Smooth does not know these keys. Press Record, or write them like Alt+1").to_string()),
            Some(c) => {
                if let Some(why) = hk::refusal(c) {
                    v.push(tr(why).to_string());
                } else {
                    if let Some(j) = hk::taken(&st.cfg.shortcut, e.at, c) {
                        v.push(format!("{} {}", tr("These keys already belong to another shortcut:"), shortcut_what(st, &st.cfg.shortcut[j])));
                    }
                    v.extend(hk::warnings(c).into_iter().map(|w| tr(w).to_string()));
                }
            }
        }
    }
    if e.kind == Kind::App {
        let t = st.draft(Field::HotkeyTarget).trim();
        if let Some(id) = guess_app(st, t).filter(|_| !t.contains(['\\', '/'])) {
            v.push(format!("{} {}", tr("Opens:"), st.app_name(&id)));
        }
    }
    // After the first press of Save the doubts stay in view until the shortcut is fixed or kept anyway.
    if e.confirmed.is_some() {
        if let Some(target) = typed_target(st, e) {
            v.extend(target_warnings(st, &Shortcut { keys: String::new(), kind: e.kind, target, enabled: true }));
        }
    }
    if let Some(m) = &e.error {
        v.push(m.clone());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::apps::App as Installed;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps =
            [("code", "Visual Studio Code"), ("notepad", "Notepad"), ("steam", "Steam")].iter().map(|(i, n)| Installed { id: i.to_string(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn the_bits_are_the_same_on_both_sides() {
        assert_eq!((hk::WIN, hk::CTRL, hk::ALT, hk::SHIFT), (keys::MOD_WIN, keys::MOD_CTRL, keys::MOD_ALT, keys::MOD_SHIFT));
    }
    #[test]
    fn apps_are_found_by_what_people_write() {
        let st = state();
        assert_eq!(resolve_app(&st, "code").as_deref(), Some("code"));
        assert_eq!(resolve_app(&st, "NOTEPAD").as_deref(), Some("notepad"));
        assert_eq!(resolve_app(&st, "visual studio code").as_deref(), Some("code"));
        // Exact for what runs; a guess only for the editor.
        assert_eq!(resolve_app(&st, "stea"), None);
        assert_eq!(resolve_app(&st, "visual studio"), None);
        assert_eq!(guess_app(&st, "stea").as_deref(), Some("steam"));
        assert_eq!(guess_app(&st, "visual studio code").as_deref(), Some("code"));
        assert_eq!(resolve_app(&st, "zzzzqq"), None);
        assert_eq!(guess_app(&st, "zzzzqq"), None);
        assert_eq!(resolve_app(&st, ""), None);
        assert_eq!(resolve_app(&st, r"C:\nowhere\x.exe"), None);
        assert_eq!(guess_app(&st, r"C:\nowhere\x.exe"), None);
    }
    #[test]
    fn an_app_whose_id_looks_like_a_path_can_have_a_shortcut() {
        const CMD: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe";
        const GAME: &str = "steam://rungameid/440";
        let mut st = state();
        st.apps.extend([(CMD, "Command Prompt"), (GAME, "Team Fortress 2")].map(|(i, n)| Installed { id: i.into(), name: n.into(), ..Default::default() }));
        let e = HkEdit { at: None, kind: Kind::App, panel: "start", recording: false, confirmed: None, error: None };
        for (id, name) in [(CMD, "Command Prompt"), (GAME, "Team Fortress 2")] {
            for typed in [name, id] {
                st.drafts.insert(Field::HotkeyTarget, TextBox::new(typed));
                assert_eq!(typed_target(&st, &e).as_deref(), Some(id), "{typed}");
            }
            let s = Shortcut { keys: "Alt+1".into(), kind: Kind::App, target: id.into(), enabled: true };
            assert!(hk::states(std::slice::from_ref(&s))[0].is_ok(), "{id}: its keys are listened to");
            assert!(!need_disk(&s), "{id}: an id is not a file");
            assert_eq!(target_missing(&st, &s), None, "{id}");
        }
        // Uninstalled, it is told as missing although nothing was asked of the disk.
        let s = Shortcut { keys: "Alt+1".into(), kind: Kind::App, target: CMD.into(), enabled: true };
        assert_eq!(target_missing(&state(), &s), Some("The app is not found"));
    }
    #[test]
    fn a_press_before_the_apps_arrived_is_done_unless_it_is_old_or_changed() {
        let s = |k: &str| Shortcut { keys: k.into(), kind: Kind::App, target: "notepad".into(), enabled: true };
        let list = [s("Alt+1"), s("Alt+2")];
        assert_eq!(still_wanted(&list, &s("Alt+2"), Duration::from_secs(3)), Some(1));
        assert_eq!(still_wanted(&list, &s("Alt+2"), EARLY), None);
        assert_eq!(still_wanted(&list, &s("Alt+3"), Duration::ZERO), None);
    }
    #[test]
    fn the_windows_of_a_program_are_told_by_its_file() {
        use smooth_platform::wins::Win;
        let mut st = state();
        let w = |h, exe: &str| Win { hwnd: h, title: String::new(), aumid: String::new(), exe: exe.into(), pid: 1, minimized: false, monitor: 0 };
        st.wins = vec![w(1, r"C:\Tools\App.exe"), w(2, r"C:\Tools\Other.exe"), w(3, r"c:\tools\app.EXE"), w(4, "")];
        assert_eq!(windows_of(&st, r"C:\Tools\app.exe"), vec![1, 3]);
        assert_eq!(windows_of(&st, "C:/Tools/app.exe"), vec![1, 3]);
        assert!(windows_of(&st, r"C:\Tools\none.exe").is_empty());
        assert!(windows_of(&st, "").is_empty());
    }
    #[test]
    fn the_doubt_stays_in_view_until_the_shortcut_is_kept() {
        let mut st = state();
        let mut e = HkEdit { at: None, kind: Kind::Command, panel: "start", recording: false, confirmed: None, error: None };
        st.drafts.insert(Field::HotkeyKeys, TextBox::new("Alt+9"));
        st.drafts.insert(Field::HotkeyTarget, TextBox::new("foobar_unknown_cmd"));
        let said = |v: Vec<String>| v.iter().any(|n| n == tr("Smooth does not know this command"));
        assert!(!said(hk_notes(&st, &e)), "not before Save was pressed");
        e.confirmed = Some("Alt+9".into());
        e.error = Some(tr("Check this, then press Save again to keep the shortcut anyway").into());
        let v = hk_notes(&st, &e);
        assert!(said(v.clone()) && v.last().is_some_and(|n| n == tr("Check this, then press Save again to keep the shortcut anyway")));
        // A file that is gone is told as well, and the doubt ends when what was written is fine.
        e.kind = Kind::Open;
        st.drafts.insert(Field::HotkeyTarget, TextBox::new(r"D:\gone\a.txt"));
        st.gone.insert(r"D:\gone\a.txt".into());
        assert!(hk_notes(&st, &e).iter().any(|n| n == tr("This file or folder is not found")));
        st.gone.clear();
        assert!(!hk_notes(&st, &e).iter().any(|n| n == tr("This file or folder is not found")));
    }
    #[test]
    fn a_removed_app_is_not_replaced_by_one_with_a_similar_name() {
        let mut st = state();
        let s = Shortcut { keys: "Alt+1".into(), kind: Kind::App, target: "steam2".into(), enabled: true };
        assert_eq!(resolve_app(&st, &s.target), None);
        assert_eq!(target_missing(&st, &s), Some("The app is not found"));
        st.apps.push(smooth_platform::apps::App { id: "steam2".into(), name: "Steam 2".into(), ..Default::default() });
        assert_eq!(target_missing(&st, &s), None);
    }
    #[test]
    fn what_is_not_on_the_disk_is_known_from_the_thread_that_looked() {
        let mut st = state();
        let file = Shortcut { keys: "Alt+2".into(), kind: Kind::Open, target: r"D:\gone\a.txt".into(), enabled: true };
        let web = Shortcut { keys: "Alt+3".into(), kind: Kind::Open, target: "https://example.com".into(), enabled: true };
        assert_eq!(target_missing(&st, &file), None);
        st.gone.insert(r"D:\gone\a.txt".into());
        assert_eq!(target_missing(&st, &file), Some("This file or folder is not found"));
        assert_eq!(target_missing(&st, &web), None);
        assert!(need_disk(&file) && !need_disk(&web));
    }
    #[test]
    fn a_network_path_of_the_config_never_goes_to_the_disk() {
        let mut st = state();
        for (kind, t) in [
            (Kind::App, r"\\h\s\a.exe"),
            (Kind::App, "//h/s/a.exe"),
            (Kind::Open, r"\\h\s\a.txt"),
            (Kind::Open, "//h/s/a.txt"),
            (Kind::Open, r"\\?\C:\a.txt"),
            (Kind::Open, r"\\.\pipe\x"),
            (Kind::Open, "relative.txt"),
        ] {
            let s = Shortcut { keys: "Alt+2".into(), kind, target: t.into(), enabled: true };
            assert!(!need_disk(&s), "{t}");
            st.cfg.shortcut.push(s);
        }
        let ok = Shortcut { keys: "Alt+4".into(), kind: Kind::Open, target: r"D:\a\b.txt".into(), enabled: true };
        st.cfg.shortcut.push(ok);
        // The same filter that `disk_targets` uses: only the good file is left.
        let left: Vec<_> = st.cfg.shortcut.iter().filter(|s| need_disk(s)).map(|s| s.target.as_str()).collect();
        assert_eq!(left, [r"D:\a\b.txt"]);
    }
    #[test]
    fn only_what_is_safe_is_done_by_a_key() {
        for a in [
            Act::Session(Session::ShutDown),
            Act::Session(Session::Restart),
            Act::Session(Session::SignOut),
            Act::Url("file:///C:/x.exe".into()),
            Act::Url(r"C:\x\evil.exe".into()),
            Act::Url("javascript:1".into()),
            // Only the Task Manager of Windows, by its full path.
            Act::Url("taskmgr.exe".into()),
            Act::LoadSettings,
            Act::Install,
            Act::Session(Session::Hibernate),
            Act::Quit,
            Act::Uninstall("x".into()),
        ] {
            assert!(!safe(&a));
        }
        for a in [
            Act::Session(Session::Lock),
            Act::Url("https://youtube.com/results?search_query=x".into()),
            Act::Url("ms-settings:display".into()),
            Act::Timer(60),
            Act::Launch("code".into()),
            Act::Url(smooth_platform::util::system("taskmgr.exe")),
        ] {
            assert!(safe(&a));
        }
    }
    #[test]
    fn only_the_working_ones_are_listened_to() {
        let mut st = state();
        let s = |k: &str, kind, t: &str, on| Shortcut { keys: k.into(), kind, target: t.into(), enabled: on };
        st.cfg.shortcut = vec![
            s("Alt+1", Kind::App, "code", true),
            s("Alt+2", Kind::App, "code", false),
            s("Ctrl+C", Kind::App, "code", true),
            s("Alt+1", Kind::Panel, "clips", true),
            s("Alt+3", Kind::Open, "javascript:1", true),
            s("Alt+4", Kind::Panel, "clips", true),
        ];
        assert_eq!(chord_table(&st.cfg), vec![(hk::ALT, 0x31, 0), (hk::ALT, 0x34, 5)]);
        // The switcher with Alt is marked; without Alt there is nothing to hold, so it is not.
        st.cfg.shortcut = vec![s("Alt+Q", Kind::Panel, "switcher", true), s("Win+Q", Kind::Panel, "switcher", true), s("Alt+W", Kind::Panel, "clips", true)];
        assert_eq!(chord_table(&st.cfg), vec![(hk::ALT, 0x51, keys::SWITCHER), (hk::WIN, 0x51, 1), (hk::ALT, 0x57, 2)]);
        st.cfg.general.user_keys = false;
        assert!(chord_table(&st.cfg).is_empty());
    }
}

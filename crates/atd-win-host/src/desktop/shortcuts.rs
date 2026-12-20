use super::*;
use serde_json::{Value, json};
use windows_sys::Win32::System::Registry::*;

pub(super) const DEFERRED: u32 = WM_APP + 60;
const PREF: *const u16 = w!("Shortcuts");
const ACTIONS: [&str; 6] = [
    "launcher",
    "capture",
    "selection",
    "toggle",
    "new",
    "search",
];
const GLOBAL: usize = 3;
type Chord = (u32, u32);

fn chord(text: &str) -> Option<Chord> {
    let (prefix, key) = text.rsplit_once('+')?;
    let mut mods = 0;
    for part in prefix.split('+') {
        let flag = match part {
            "Control" | "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            _ => return None,
        };
        if mods & flag != 0 {
            return None;
        }
        mods |= flag;
    }
    let vk = match key {
        "Space" => VK_SPACE,
        "Enter" => VK_RETURN,
        "Tab" => VK_TAB,
        "Escape" => VK_ESCAPE,
        "Backspace" => VK_BACK,
        "Delete" => VK_DELETE,
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
            u16::from(key.as_bytes()[0].to_ascii_uppercase())
        }
        _ => {
            VK_F1
                + key
                    .strip_prefix('F')?
                    .parse::<u16>()
                    .ok()
                    .filter(|x| (1..=11).contains(x))?
                - 1
        }
    };
    if mods & (MOD_CONTROL | MOD_ALT) == 0
        || (mods == MOD_CONTROL && vk == VK_S)
        || (mods == MOD_ALT && matches!(vk, VK_TAB | VK_F4))
        || (mods == MOD_CONTROL | MOD_ALT && vk == VK_DELETE)
    {
        return None;
    }
    Some((mods, vk.into()))
}

fn parse(keys: &Value) -> Option<[Chord; 6]> {
    if keys.as_object()?.len() != ACTIONS.len() {
        return None;
    }
    let mut result = [(0, 0); 6];
    for (i, name) in ACTIONS.iter().enumerate() {
        let key = keys[*name].as_str()?;
        if key.len() > 40 {
            return None;
        }
        let pair = chord(key)?;
        if result[..i].contains(&pair) {
            return None;
        }
        result[i] = pair;
    }
    Some(result)
}

fn saved() -> Option<Value> {
    let mut data = [0u8; 1024];
    let mut len = data.len() as u32;
    // SAFETY: RegGetValueW is limited to the stack buffer and the expected type.
    if unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            tray::PREFS,
            PREF,
            RRF_RT_REG_BINARY,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut len,
        )
    } != 0
    {
        return None;
    }
    serde_json::from_slice(&data[..len as usize]).ok()
}

fn persist(keys: &Value) -> bool {
    let bytes = keys.to_string();
    // SAFETY: RegSetKeyValueW copies the UTF-8 bytes before returning.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            tray::PREFS,
            PREF,
            REG_BINARY,
            bytes.as_ptr().cast(),
            bytes.len() as u32,
        ) == 0
    }
}

pub(super) struct Bindings {
    keys: Value,
    codes: [Chord; 6],
    ids: [Option<i32>; GLOBAL],
}
fn register(h: HWND, id: i32, c: Chord) -> bool {
    // SAFETY: registered on the owner thread with an app-private identifier.
    unsafe { RegisterHotKey(h, id, c.0 | MOD_NOREPEAT, c.1) != 0 }
}
fn release_except(h: HWND, ids: &[Option<i32>], keep: &[Option<i32>]) {
    for id in ids.iter().flatten() {
        if !keep.contains(&Some(*id)) {
            // SAFETY: we own all the registrations in ids.
            unsafe {
                UnregisterHotKey(h, *id);
            }
        }
    }
}
impl Bindings {
    pub(super) fn load() -> Self {
        let keys = saved().filter(|k| parse(k).is_some()).unwrap_or_else(|| {
            json!({
                "launcher":"Alt+Space","capture":"Control+Alt+X","selection":"Control+Alt+S",
                "toggle":"Alt+Enter","new":"Control+N","search":"Control+K"
            })
        });
        Self {
            codes: parse(&keys).expect("default shortcuts"),
            keys,
            ids: [None; GLOBAL],
        }
    }
    pub(super) fn primary(&self) -> bool {
        self.ids[0].is_some()
    }
    pub(super) fn launcher(&self) -> &str {
        self.keys["launcher"].as_str().unwrap_or_default()
    }
    pub(super) fn release(&self, h: HWND) {
        release_except(h, &self.ids, &[])
    }
    pub(super) fn uses(&self, vk: u32) -> bool {
        self.codes.contains(&(MOD_CONTROL | MOD_ALT, vk))
    }
    fn replace(&mut self, h: HWND, keys: &Value) -> Result<(), &'static str> {
        let codes = parse(keys).ok_or("快捷键重复或不受支持，请使用其他组合键。")?;
        // Reuse existing registrations, including swaps. Acquire other chords before
        // releasing a single old one, so a conflict never loses a working binding.
        let mut next = [None; GLOBAL];
        for i in 0..GLOBAL {
            let code = codes[i];
            if let Some(j) = self.codes[..GLOBAL].iter().position(|&c| c == code)
                && self.ids[j].is_some()
            {
                next[i] = self.ids[j];
                continue;
            }
            let id = (10..=16)
                .find(|id| !self.ids.contains(&Some(*id)) && !next.contains(&Some(*id)))
                .expect("six slots");
            if register(h, id, code) {
                next[i] = Some(id);
            } else if self.codes[i] != code || self.keys == *keys {
                release_except(h, &next, &self.ids);
                return Err("全局快捷键已被占用，原设置已保留。");
            }
        }
        if !persist(keys) {
            release_except(h, &next, &self.ids);
            return Err("快捷键保存失败，原设置已保留。");
        }
        release_except(h, &self.ids, &next);
        *self = Self {
            codes,
            ids: next,
            keys: keys.clone(),
        };
        Ok(())
    }
}

impl App {
    pub(super) fn register_shortcuts(&mut self) {
        for i in 0..GLOBAL {
            let id = i as i32 + 10;
            self.shortcuts.ids[i] = register(self.h, id, self.shortcuts.codes[i]).then_some(id);
        }
        self.register_key();
        if self.shortcuts.ids.contains(&None) {
            self.tray(NIM_MODIFY, Some("部分全局快捷键已被占用，可在设置中更换。"));
        }
    }

    pub(super) fn update_shortcuts(&mut self, keys: &Value) {
        let backup = tray::KEYS[self.hotkey as usize].1;
        let err = if self.backup_registered
            && parse(keys).is_some_and(|codes| codes.contains(&(MOD_CONTROL | MOD_ALT, backup)))
        {
            Some("与托盘备用快捷键冲突，请更换组合键。")
        } else {
            self.shortcuts.replace(self.h, keys).err()
        };
        self.send_shortcuts(err);
    }

    pub(super) fn send_shortcuts(&self, error: Option<&str>) {
        let unavailable = self
            .shortcuts
            .ids
            .iter()
            .enumerate()
            .filter(|(_, id)| id.is_none())
            .map(|(i, _)| ACTIONS[i])
            .collect::<Vec<_>>();
        self.post(
            json!({"type":"shortcuts","primary":self.shortcuts.primary(),
            "backup": self.backup_registered.then_some(tray::KEYS[self.hotkey as usize].0),
            "keys": self.shortcuts.keys,"unavailable":unavailable,"error":error}),
        );
    }

    pub(super) fn hotkey(&mut self, id: u16, l: LPARAM) {
        let code = (
            l as u32 & (MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN),
            (l as u32 >> 16) & 0xffff,
        );
        if id == 1
            && self.backup_registered
            && code == (MOD_CONTROL | MOD_ALT, tray::KEYS[self.hotkey as usize].1)
        {
            self.toggle();
            return;
        }
        if let Some(index) = self
            .shortcuts
            .ids
            .iter()
            .position(|x| *x == Some(i32::from(id)))
            && self.shortcuts.codes[index] == code
        {
            match index {
                0 => self.toggle(),
                1 => screen::shortcut(self),
                _ => assist::start(self),
            }
        }
    }
}

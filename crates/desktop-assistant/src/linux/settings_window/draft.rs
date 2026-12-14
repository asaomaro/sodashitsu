use sodashitsu_desktop_assistant::{
    portrait_catalog::Character,
    preferences::{
        AppearancePreferences, DesktopTheme, PortraitPreferences, Preferences, VoicePreferences,
        WindowLayer, origin,
    },
};
use sodashitsu_management_client::loopback::Loopback;
use std::path::Path;

pub const COUNT: usize = 10;
pub const URL: usize = 0;
pub const CHARACTER: usize = 1;
pub const SIZE: usize = 2;
pub const MOTION: usize = 3;
pub const PROFILE: usize = 4;
pub const ENABLED: usize = 5;
pub const MUTED: usize = 6;
pub const THEME: usize = 7;
pub const WINDOW_LAYER: usize = 8;
pub const TRAY: usize = 9;
pub const NAMES: [&str; COUNT] = [
    "接続先",
    "素材",
    "サイズ",
    "動きの抑制",
    "プロファイル・話者",
    "音声有効",
    "ミュート",
    "デスクトップテーマ",
    "窓レイヤー",
    "トレイ常駐",
];

#[derive(Clone, PartialEq, Eq)]
pub struct Values {
    pub url: String,
    pub character: Character,
    pub size: i32,
    pub reduced: bool,
    pub custom_material: Option<String>,
    pub profile: String,
    pub speaker: Option<i32>,
    pub enabled: bool,
    pub muted: bool,
    pub theme: DesktopTheme,
    pub window_layer: WindowLayer,
    pub tray_enabled: bool,
}
impl Values {
    pub fn from_preferences(value: &Preferences) -> Self {
        Self {
            url: value.server_origin.map(origin).unwrap_or_default(),
            character: value.portrait.character,
            size: value.portrait.size,
            reduced: value.portrait.reduced_motion,
            custom_material: value.portrait.custom_material.clone(),
            profile: value.voice.profile.clone().unwrap_or_default(),
            speaker: value.voice.speaker,
            enabled: value.voice.enabled,
            muted: value.voice.muted,
            theme: value.appearance.theme,
            window_layer: value.appearance.window_layer,
            tray_enabled: value.appearance.tray_enabled,
        }
    }
    pub fn validated(&self) -> Result<Preferences, &'static str> {
        let url = self.url.trim();
        let server_origin = if url.is_empty() {
            None
        } else {
            Some(
                Loopback::parse(url)
                    .map_err(|_| "このPCの数値ループバックURLとポートを入力してください。")?,
            )
        };
        let profile = if self.profile.is_empty() {
            None
        } else {
            if self.profile.len() > 4096
                || self.profile.contains('\0')
                || !Path::new(&self.profile).is_absolute()
            {
                return Err("プロファイルは4096バイト以下の絶対パスを指定してください。");
            }
            Some(self.profile.clone())
        };
        if !(64..=512).contains(&self.size)
            || self.speaker.is_some_and(|n| n < 0)
            || (profile.is_none() && self.speaker.is_some())
        {
            return Err("立ち絵または話者の値を確認してください。");
        }
        Ok(Preferences {
            server_origin,
            portrait: PortraitPreferences {
                character: self.character,
                size: self.size,
                reduced_motion: self.reduced,
                custom_material: self.custom_material.clone(),
            },
            voice: VoicePreferences {
                profile,
                speaker: self.speaker,
                enabled: self.enabled,
                muted: self.muted,
            },
            appearance: AppearancePreferences {
                theme: self.theme,
                window_layer: self.window_layer,
                tray_enabled: self.tray_enabled,
            },
        })
    }
    fn same(&self, other: &Self, field: usize) -> bool {
        match field {
            URL => self.url == other.url,
            CHARACTER => self.character == other.character,
            SIZE => self.size == other.size,
            MOTION => self.reduced == other.reduced,
            PROFILE => self.profile == other.profile && self.speaker == other.speaker,
            ENABLED => self.enabled == other.enabled,
            MUTED => self.muted == other.muted,
            THEME => self.theme == other.theme,
            WINDOW_LAYER => self.window_layer == other.window_layer,
            TRAY => self.tray_enabled == other.tray_enabled,
            _ => unreachable!(),
        }
    }
    fn copy_field(&mut self, other: &Self, field: usize) {
        match field {
            URL => self.url = other.url.clone(),
            CHARACTER => self.character = other.character,
            SIZE => self.size = other.size,
            MOTION => self.reduced = other.reduced,
            PROFILE => {
                self.profile = other.profile.clone();
                self.speaker = other.speaker;
            }
            ENABLED => self.enabled = other.enabled,
            MUTED => self.muted = other.muted,
            THEME => self.theme = other.theme,
            WINDOW_LAYER => self.window_layer = other.window_layer,
            TRAY => self.tray_enabled = other.tray_enabled,
            _ => unreachable!(),
        }
    }
    pub fn describe(&self, name: &str) -> String {
        match name {
            "接続先" => {
                if self.url.is_empty() {
                    "未設定".into()
                } else {
                    self.url.clone()
                }
            }
            "素材" => sodashitsu_desktop_assistant::portrait_catalog::ARTWORKS
                .iter()
                .find(|(id, _, _)| *id == self.character)
                .map(|(_, _, name)| (*name).to_owned())
                .unwrap_or_default(),
            "サイズ" => self.size.to_string(),
            "動きの抑制" => if self.reduced { "抑える" } else { "通常" }.into(),
            "プロファイル・話者" => format!(
                "{} / {}",
                if self.profile.is_empty() {
                    "未設定"
                } else {
                    &self.profile
                },
                self.speaker
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "既定".into())
            ),
            "音声有効" => if self.enabled { "有効" } else { "無効" }.into(),
            "ミュート" => if self.muted { "ミュート" } else { "解除" }.into(),
            "デスクトップテーマ" => match self.theme {
                DesktopTheme::System => "システム",
                DesktopTheme::Light => "ライト",
                DesktopTheme::Dark => "ダーク",
            }
            .into(),
            "窓レイヤー" => match self.window_layer {
                WindowLayer::Normal => "通常",
                WindowLayer::AlwaysOnTop => "常に手前",
            }
            .into(),
            "トレイ常駐" => if self.tray_enabled {
                "有効"
            } else {
                "無効"
            }
            .into(),
            _ => String::new(),
        }
    }
}

#[derive(Clone)]
pub struct Save {
    pub id: u64,
    pub expected: Option<Preferences>,
    pub candidate: Preferences,
    pub generations: [u64; COUNT],
}
#[derive(Clone)]
pub struct Reload {
    pub id: u64,
    pub keep: bool,
    pub generations: [u64; COUNT],
    pub dirty: [bool; COUNT],
    pub base: Values,
}
pub struct Draft {
    pub base: Option<Preferences>,
    pub values: Values,
    pub generations: [u64; COUNT],
    pub ready: bool,
}
impl Draft {
    pub fn new() -> Self {
        Self {
            base: None,
            values: Values::from_preferences(&Preferences::default()),
            generations: [0; COUNT],
            ready: false,
        }
    }
    pub fn edit(&mut self, values: Values) -> bool {
        let audio = !(PROFILE..=MUTED).all(|field| self.values.same(&values, field));
        for field in 0..COUNT {
            if !self.values.same(&values, field) {
                self.generations[field] = self.generations[field].wrapping_add(1);
            }
        }
        self.values = values;
        audio
    }
    pub fn dirty_against(&self, base: &Values) -> [bool; COUNT] {
        std::array::from_fn(|i| !self.values.same(base, i))
    }
    pub fn dirty(&self) -> bool {
        self.dirty_against(&Values::from_preferences(
            &self.base.clone().unwrap_or_default(),
        ))
        .into_iter()
        .any(|v| v)
    }
    pub fn cancel(&mut self) -> bool {
        self.edit(Values::from_preferences(
            &self.base.clone().unwrap_or_default(),
        ))
    }
    pub fn save(&self, id: u64) -> Result<Save, &'static str> {
        Ok(Save {
            id,
            expected: self.base.clone(),
            candidate: self.values.validated()?,
            generations: self.generations,
        })
    }
    pub fn saved(&mut self, save: &Save) {
        let value = Values::from_preferences(&save.candidate);
        for i in 0..COUNT {
            if self.generations[i] == save.generations[i] {
                self.values.copy_field(&value, i);
            }
        }
        self.base = Some(save.candidate.clone());
        self.ready = true;
    }
    pub fn reload(&self, id: u64, keep: bool) -> Reload {
        let base = Values::from_preferences(&self.base.clone().unwrap_or_default());
        Reload {
            id,
            keep,
            generations: self.generations,
            dirty: self.dirty_against(&base),
            base,
        }
    }
    pub fn loaded(&mut self, load: &Reload, latest: Option<Preferences>) -> Vec<&'static str> {
        let fresh = Values::from_preferences(&latest.clone().unwrap_or_default());
        let mut next = fresh.clone();
        let mut conflicts = Vec::new();
        if load.keep {
            for i in 0..COUNT {
                let changed = load.generations[i] != self.generations[i];
                if load.dirty[i] || changed {
                    if !fresh.same(&load.base, i) && !fresh.same(&self.values, i) {
                        conflicts.push(NAMES[i]);
                    }
                    next.copy_field(&self.values, i);
                }
            }
        }
        self.values = next;
        self.base = latest;
        self.ready = true;
        conflicts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_completion_preserves_later_edits_and_cancel_uses_new_base() {
        let mut draft = Draft::new();
        draft.ready = true;
        let mut first = draft.values.clone();
        first.size = 300;
        draft.edit(first);
        let save = draft.save(1).unwrap();
        let mut later = draft.values.clone();
        later.size = 400;
        draft.edit(later);
        draft.saved(&save);
        assert_eq!(draft.values.size, 400);
        assert!(draft.dirty());
        draft.cancel();
        assert_eq!(draft.values.size, 300);
        assert!(!draft.dirty());
    }
    #[test]
    fn reload_keeps_dirty_and_later_edits_and_reports_same_field_conflicts() {
        let mut draft = Draft::new();
        draft.ready = true;
        let mut edited = draft.values.clone();
        edited.size = 300;
        draft.edit(edited);
        let reload = draft.reload(2, true);
        let mut later = draft.values.clone();
        later.enabled = true;
        draft.edit(later);
        let mut other = Preferences::default();
        other.portrait.size = 450;
        other.voice.muted = true;
        assert_eq!(draft.loaded(&reload, Some(other)), vec!["サイズ"]);
        assert_eq!(draft.values.size, 300);
        assert!(draft.values.enabled && draft.values.muted);
    }
    #[test]
    fn cancel_during_save_does_not_erase_the_accepted_snapshot() {
        let mut draft = Draft::new();
        draft.ready = true;
        let mut edited = draft.values.clone();
        edited.size = 320;
        draft.edit(edited);
        let save = draft.save(1).unwrap();
        draft.cancel();
        draft.saved(&save);
        assert_eq!(draft.values.size, 192);
        assert_eq!(draft.base.as_ref().unwrap().portrait.size, 320);
        assert!(draft.dirty());
    }
    #[test]
    fn separate_windows_keep_different_fields_when_reloading_after_conflict() {
        let mut first = Draft::new();
        let mut second = Draft::new();
        first.ready = true;
        second.ready = true;
        let mut a = first.values.clone();
        a.size = 256;
        first.edit(a);
        let saved = first.save(1).unwrap();
        first.saved(&saved);
        let mut b = second.values.clone();
        b.muted = true;
        second.edit(b);
        let request = second.reload(2, true);
        assert!(second.loaded(&request, first.base.clone()).is_empty());
        assert_eq!(second.values.size, 256);
        assert!(second.values.muted);
        assert!(second.save(3).unwrap().expected.is_some());
    }

    #[test]
    fn cancel_distinguishes_url_edits_from_voice_changes() {
        let mut draft = Draft::new();
        let mut saved = Preferences::default();
        saved.voice.profile = Some("/voice.json".into());
        saved.voice.speaker = Some(7);
        let load = draft.reload(1, false);
        draft.loaded(&load, Some(saved));
        let mut edited = draft.values.clone();
        edited.url = "http://127.0.0.1:1234".into();
        draft.edit(edited);
        assert!(!draft.cancel());
        assert!(draft.values.url.is_empty());
        assert_eq!(draft.values.profile, "/voice.json");
        assert_eq!(draft.values.speaker, Some(7));
        let mut edited = draft.values.clone();
        edited.speaker = Some(8);
        draft.edit(edited);
        assert!(draft.cancel());
        assert_eq!(draft.values.profile, "/voice.json");
        assert_eq!(draft.values.speaker, Some(7));
        assert!(!draft.dirty());
    }
}

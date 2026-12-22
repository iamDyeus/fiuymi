use crate::mask::{Masker, Rule};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Master switch for the display names.
    pub masking: bool,
    pub rules: Vec<Rule>,
    /// Search URL with `%s` where the query goes.
    pub search: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            masking: true,
            rules: vec![],
            search: "https://www.google.com/search?q=%s".into(),
        }
    }
}

impl Settings {
    fn path(app: &AppHandle) -> tauri::Result<PathBuf> {
        Ok(app.path().app_config_dir()?.join("settings.json"))
    }

    pub fn load(app: &AppHandle) -> Settings {
        Self::path(app)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .and_then(|s| s.checked().ok())
            .unwrap_or_default()
    }

    pub fn save(&self, app: &AppHandle) -> Result<(), String> {
        let path = Self::path(app).map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| format!("Could not save settings: {e}"))
    }

    /// Normalises the rules and rejects anything unusable.
    pub fn checked(mut self) -> Result<Settings, String> {
        self.rules = self
            .rules
            .iter()
            .map(|r| {
                let mut rule = Rule::parse(&r.real, &r.alias)?;
                rule.texts = r.texts.iter().filter(|t| !t.find.trim().is_empty()).cloned().collect();
                rule.images = r.images.iter().filter(|i| i.is_valid()).cloned().collect();
                Ok(rule)
            })
            .collect::<Result<_, String>>()?;
        for (i, rule) in self.rules.iter().enumerate() {
            if self.rules[..i].iter().any(|r| r.alias == rule.alias || r.real == rule.real) {
                return Err(format!("{} is listed twice", rule.alias));
            }
        }
        if !self.search.starts_with("https://") || !self.search.contains("%s") {
            self.search = Settings::default().search;
        }
        Ok(self)
    }

    pub fn masker(&self) -> Masker<'_> {
        Masker::new(self.masking, &self.rules)
    }
}

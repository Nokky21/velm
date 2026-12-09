#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalSuiteSettings {
    pub(crate) ai_enabled: bool,
    pub(crate) ai_server: String,
    pub(crate) ai_model: String,
    pub(crate) repos_enabled: bool,
    pub(crate) claude_enabled: bool,
    pub(crate) sql_enabled: bool,
    pub(crate) auto_open_suite: bool,
    pub(crate) startup_layout: String,
    pub(crate) local_agent: String,
}

impl Default for LocalSuiteSettings {
    fn default() -> Self {
        Self {
            ai_enabled: true,
            ai_server: "auto".to_string(),
            ai_model: String::new(),
            repos_enabled: true,
            claude_enabled: true,
            sql_enabled: false,
            auto_open_suite: false,
            startup_layout: "minimal".to_string(),
            local_agent: String::new(),
        }
    }
}

pub(crate) fn read_local_suite_settings() -> LocalSuiteSettings {
    read_local_suite_settings_at(&super::config_path())
}

pub(crate) fn read_local_suite_settings_at(path: &std::path::Path) -> LocalSuiteSettings {
    let Ok(Some(raw)) = super::io::read_optional_config(path) else {
        return LocalSuiteSettings::default();
    };
    let Ok(parsed) = raw.parse::<toml::Value>() else {
        return LocalSuiteSettings::default();
    };
    let term = parsed.get("term");
    let bool_or = |section: &str, key: &str, fallback: bool| {
        term.and_then(|t| t.get(section))
            .and_then(|s| s.get(key))
            .and_then(toml::Value::as_bool)
            .unwrap_or(fallback)
    };
    let str_at = |section: &str, key: &str, fallback: &str| {
        term.and_then(|t| t.get(section))
            .and_then(|s| s.get(key))
            .and_then(toml::Value::as_str)
            .unwrap_or(fallback)
            .to_string()
    };
    let auto_open_suite = bool_or("startup", "auto_open_suite", false);
    let default_layout = if auto_open_suite {
        "dashboard"
    } else {
        "minimal"
    };
    let startup_layout = str_at("startup", "layout", default_layout);
    LocalSuiteSettings {
        ai_enabled: bool_or("ai", "enabled", true),
        ai_server: str_at("ai", "server", "auto"),
        ai_model: str_at("ai", "model", ""),
        repos_enabled: bool_or("repos", "enabled", true),
        claude_enabled: bool_or("claude", "enabled", true),
        sql_enabled: bool_or("sql", "enabled", false),
        auto_open_suite,
        startup_layout,
        local_agent: str_at("startup", "local_agent", ""),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ConfigEdit<'a> {
    Theme(&'a str),
    StatusIndicators(super::StatusIndicatorStyle),
    Sound(bool),
    ToastDelivery(super::ToastDelivery),
    TermAi {
        enabled: bool,
        server: &'a str,
    },
    TermAiModel {
        enabled: bool,
        server: &'a str,
        url: &'a str,
        model: &'a str,
    },
    TermTool {
        section: &'a str,
        enabled: bool,
    },
    TermStartup {
        auto_open_suite: bool,
        startup_layout: &'a str,
        local_agent: &'a str,
    },
}

impl ConfigEdit<'_> {
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Theme(_) => "theme",
            Self::StatusIndicators(_) => "status indicators",
            Self::Sound(_) => "sound setting",
            Self::ToastDelivery(_) => "toast setting",
            Self::TermAi { .. } => "local AI setting",
            Self::TermAiModel { .. } => "local AI model selection",
            Self::TermTool { .. } => "local suite setting",
            Self::TermStartup { .. } => "startup auto-launch setting",
        }
    }

    pub(crate) fn apply(self, content: &str) -> String {
        match self {
            Self::Theme(name) => {
                let content =
                    super::upsert_section_value(content, "theme", "name", &format!("\"{name}\""));
                super::upsert_section_bool(&content, "theme", "auto_switch", false)
            }
            Self::StatusIndicators(style) => super::upsert_section_value(
                content,
                "ui",
                "status_indicators",
                &format!("\"{}\"", style.as_str()),
            ),
            Self::Sound(enabled) => {
                super::upsert_section_bool(content, "ui.sound", "enabled", enabled)
            }
            Self::ToastDelivery(delivery) => {
                let value = match delivery {
                    super::ToastDelivery::Off => "\"off\"",
                    super::ToastDelivery::Herdr => "\"herdr\"",
                    super::ToastDelivery::Terminal => "\"terminal\"",
                    super::ToastDelivery::System => "\"system\"",
                };
                let content = super::upsert_section_value(content, "ui.toast", "delivery", value);
                super::remove_section_key(&content, "ui.toast", "enabled")
            }
            Self::TermAi { enabled, server } => {
                let content = super::upsert_section_bool(content, "term.ai", "enabled", enabled);
                let escaped = server.replace('\\', "\\\\").replace('"', "\\\"");
                super::upsert_section_value(
                    &content,
                    "term.ai",
                    "server",
                    &format!("\"{escaped}\""),
                )
            }
            Self::TermAiModel {
                enabled,
                server,
                url,
                model,
            } => {
                let content = super::upsert_section_bool(content, "term.ai", "enabled", enabled);
                let escaped_server = server.replace('\\', "\\\\").replace('"', "\\\"");
                let content = super::upsert_section_value(
                    &content,
                    "term.ai",
                    "server",
                    &format!("\"{escaped_server}\""),
                );
                let content = if url.trim().is_empty() {
                    super::remove_section_key(&content, "term.ai", "url")
                } else {
                    let escaped_url = url.trim().replace('\\', "\\\\").replace('"', "\\\"");
                    super::upsert_section_value(
                        &content,
                        "term.ai",
                        "url",
                        &format!("\"{escaped_url}\""),
                    )
                };
                let escaped_model = model.trim().replace('\\', "\\\\").replace('"', "\\\"");
                super::upsert_section_value(
                    &content,
                    "term.ai",
                    "model",
                    &format!("\"{escaped_model}\""),
                )
            }
            Self::TermTool { section, enabled } => {
                super::upsert_section_bool(content, section, "enabled", enabled)
            }
            Self::TermStartup {
                auto_open_suite,
                startup_layout,
                local_agent,
            } => {
                let content = super::upsert_section_bool(
                    content,
                    "term.startup",
                    "auto_open_suite",
                    auto_open_suite,
                );
                let escaped_layout = startup_layout.replace('\\', "\\\\").replace('"', "\\\"");
                let content = super::upsert_section_value(
                    &content,
                    "term.startup",
                    "layout",
                    &format!("\"{escaped_layout}\""),
                );
                let escaped = local_agent.replace('\\', "\\\\").replace('"', "\\\"");
                super::upsert_section_value(
                    &content,
                    "term.startup",
                    "local_agent",
                    &format!("\"{escaped}\""),
                )
            }
        }
    }
}

pub(crate) fn update_file_at(
    path: &std::path::Path,
    description: &str,
    update: impl FnOnce(&str) -> String,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("failed to create config directory: {error}"))?;
    }
    let content = match super::io::read_optional_config(path) {
        Ok(Some(content)) => content,
        Ok(None) => String::new(),
        Err(error) => {
            return Err(format!(
                "failed to read config before saving {description}: {error}"
            ));
        }
    };
    std::fs::write(path, update(&content))
        .map_err(|error| format!("failed to save {description}: {error}"))
}

pub(crate) fn write_edit(edit: ConfigEdit<'_>) -> Result<(), String> {
    update_file_at(&super::config_path(), edit.description(), |content| {
        edit.apply(content)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_file_at_does_not_move_a_leading_bom_into_the_file() {
        let dir = std::env::temp_dir().join(format!("herdr-config-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            b"\xEF\xBB\xBF[terminal]\ndefault_shell = \"pwsh.exe\"\n",
        )
        .unwrap();

        update_file_at(&path, "onboarding setting", |content| {
            crate::config::upsert_top_level_bool(content, "onboarding", false)
        })
        .unwrap();

        let written = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(dir);

        assert!(
            !written.contains('\u{feff}'),
            "unexpected BOM in {written:?}"
        );
        assert!(
            toml::from_str::<toml::Value>(&written).is_ok(),
            "written config is not valid TOML: {written:?}"
        );
    }
}

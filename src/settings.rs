//! 앱 설정 저장/로드 (TOML, OS별 사용자 설정 폴더)

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// 단축 버튼 그룹 수
pub const SHORTCUT_GROUP_COUNT: usize = 10;
/// 그룹당 단축 버튼 수
pub const SHORTCUTS_PER_GROUP: usize = 10;
/// 단축 버튼 전체 수
pub const SHORTCUT_COUNT: usize = SHORTCUT_GROUP_COUNT * SHORTCUTS_PER_GROUP;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutSetting {
    pub name: String,
    pub format: String,
    pub data: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppSettings {
    /// 마지막으로 사용한 모드: Serial / TCP Client / TCP Server / UDP
    pub mode: String,
    pub serial_port: String,
    pub baud_rate: String,
    pub serial_data_bits: String,
    pub serial_parity: String,
    pub serial_stop_bits: String,
    pub host: String,
    pub remote_port: u16,
    pub local_port: u16,
    pub send_format: String,
    pub receive_view: String,
    /// MCP 서버 자동 시작 여부
    #[serde(default = "default_mcp_enabled")]
    pub mcp_enabled: bool,
    /// MCP 서버 포트 (127.0.0.1)
    #[serde(default = "default_mcp_port")]
    pub mcp_port: u16,
    /// 시작 시 업데이트 확인 여부
    #[serde(default = "default_update_enabled")]
    pub update_enabled: bool,
    pub shortcut_tab_names: Vec<String>,
    pub shortcuts: Vec<ShortcutSetting>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut settings = AppSettings {
            mode: "Serial".to_string(),
            serial_port: String::new(),
            baud_rate: "115200".to_string(),
            serial_data_bits: "8".to_string(),
            serial_parity: "None".to_string(),
            serial_stop_bits: "1".to_string(),
            host: "127.0.0.1".to_string(),
            remote_port: 5000,
            local_port: 5001,
            send_format: "ASCII".to_string(),
            receive_view: "ASCII + HEX".to_string(),
            mcp_enabled: true,
            mcp_port: 8765,
            update_enabled: true,
            shortcut_tab_names: Vec::new(),
            shortcuts: Vec::new(),
        };
        settings.ensure_shortcut_defaults();
        settings
    }
}

impl AppSettings {
    /// 부족한 단축 탭 이름/단축 버튼을 기본값으로 채운다.
    pub fn ensure_shortcut_defaults(&mut self) {
        while self.shortcut_tab_names.len() < SHORTCUT_GROUP_COUNT {
            let n = self.shortcut_tab_names.len() + 1;
            self.shortcut_tab_names.push(format!("Group {n}"));
        }
        while self.shortcuts.len() < SHORTCUT_COUNT {
            let n = self.shortcuts.len() + 1;
            self.shortcuts.push(ShortcutSetting {
                name: format!("S{n}"),
                format: "ASCII".to_string(),
                data: String::new(),
            });
        }
    }

    /// 설정 파일에서 로드한다. 파일이 없거나 파싱 실패 시 기본값 반환.
    pub fn load() -> AppSettings {
        let path = settings_path();
        if let Some(path) = &path {
            if let Ok(text) = fs::read_to_string(path) {
                if let Ok(mut settings) = toml::from_str::<AppSettings>(&text) {
                    settings.ensure_shortcut_defaults();
                    return settings;
                }
            }
        }
        AppSettings::default()
    }

    /// 현재 설정을 파일에 저장한다.
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = settings_path() else {
            return Err("설정 파일 경로를 찾을 수 없습니다.".to_string());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("설정 폴더 생성 실패: {e}"))?;
        }
        let text = toml::to_string(self).map_err(|e| format!("설정 직렬화 실패: {e}"))?;
        fs::write(&path, text).map_err(|e| format!("설정 저장 실패: {e}"))
    }
}

fn default_mcp_enabled() -> bool {
    true
}

fn default_mcp_port() -> u16 {
    8765
}

fn default_update_enabled() -> bool {
    true
}

/// 설정 파일 경로: OS 사용자 설정 폴더 아래 reblessTerm/settings.toml
fn settings_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| {
        let mut path = d.config_dir().to_path_buf();
        path.push("reblessTerm");
        path.push("settings.toml");
        path
    })
}

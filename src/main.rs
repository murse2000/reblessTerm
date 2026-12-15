//! reblessTerm - Serial/TCP/UDP 통신 테스트 프로그램 (egui GUI)
//!
//! 디자인: 벤치 계측기(오실로스코프) 콘셉트. 모니터를 깊게 가라앉힌 측정창 웰로 만들고,
//! 나머지는 헤어라인과 절제된 민트 액센트로 유지한다.

mod codec;
mod mcp_server;
mod settings;
mod transport;
mod updater;

use std::fs::File;
use std::io::BufWriter;
use std::io::Write as _;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use chrono::Local;
use egui::{Color32, RichText, Stroke, Ui};

use mcp_server::{AppCommand, Reply};
use serde_json::{json, Value};
use settings::{AppSettings, SHORTCUTS_PER_GROUP, SHORTCUT_GROUP_COUNT};
use transport::{Connection, TransportEvent};

// 색상 토큰 (기존 WinForms 팔레트 계승 + 측정창 웰/프리셋 키 톤 추가)
const APP_BACK: Color32 = Color32::from_rgb(14, 18, 24);
const PANEL_BACK: Color32 = Color32::from_rgb(24, 30, 38);
const PANEL_BORDER: Color32 = Color32::from_rgb(47, 57, 70);
const FIELD_BACK: Color32 = Color32::from_rgb(17, 22, 29);
const WELL_BACK: Color32 = Color32::from_rgb(10, 14, 20);
const KEY_BACK: Color32 = Color32::from_rgb(29, 37, 47);
const KEY_BORDER: Color32 = Color32::from_rgb(53, 66, 80);
const KEY_BORDER_ACTIVE: Color32 = Color32::from_rgb(58, 82, 93);
const TEXT_MAIN: Color32 = Color32::from_rgb(236, 242, 248);
const TEXT_MUTED: Color32 = Color32::from_rgb(147, 159, 174);
const TEXT_DIM: Color32 = Color32::from_rgb(92, 104, 121);
const ACCENT: Color32 = Color32::from_rgb(35, 197, 160);
const ACCENT_TEXT: Color32 = Color32::from_rgb(5, 22, 20);
const RX_RED: Color32 = Color32::from_rgb(238, 104, 104);
const IDLE_FILL: Color32 = Color32::from_rgb(21, 27, 35);

const BAUD_RATES: [&str; 8] = [
    "9600", "19200", "38400", "57600", "115200", "230400", "460800", "921600",
];
const DATA_BITS_OPTIONS: [&str; 4] = ["5", "6", "7", "8"];
// serialport 크레이트가 지원하는 패리티만 제공한다.
const PARITY_OPTIONS: [&str; 3] = ["None", "Odd", "Even"];
// serialport 크레이트가 지원하는 스톱 비트만 제공한다.
const STOP_BITS_OPTIONS: [&str; 2] = ["1", "2"];
const SEND_FORMATS: [&str; 2] = ["ASCII", "HEX"];
/// 연결 중 설정 변경 거부 메시지
const ERR_SETTINGS_LOCKED: &str = "연결 중에는 설정을 변경할 수 없습니다.";
const RECEIVE_VIEWS: [&str; 3] = ["ASCII", "HEX", "ASCII + HEX"];

/// 연결 탭
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionTab {
    Serial,
    Tcp,
    Udp,
}

/// TCP 역할
#[derive(Clone, Copy, PartialEq, Eq)]
enum TcpRole {
    Client,
    Server,
}

/// 모니터에 표시되는 한 줄
struct MonitorLine {
    timestamp: String,
    direction: String,
    body: String,
}

/// 단축 버튼 편집 다이얼로그 상태
struct ShortcutEditState {
    index: usize,
    name: String,
    format: String,
    data: String,
    error: String,
}

/// 업데이트 확인/다운로드에서 GUI로 전달하는 메시지
enum UpdaterMessage {
    CheckFinished {
        manual: bool,
        result: Result<Option<updater::ReleaseInfo>, String>,
    },
    DownloadFinished {
        path: std::path::PathBuf,
    },
    DownloadFailed {
        error: String,
    },
}

/// 사용자에게 안내할 새 버전 정보
struct PendingUpdate {
    tag: String,
    name: String,
    notes: String,
    asset_url: String,
}

struct SerialTermApp {
    settings: AppSettings,
    tab: ConnectionTab,
    tcp_role: TcpRole,
    serial_ports: Vec<String>,
    connection: Option<Connection>,
    event_rx: Option<mpsc::Receiver<TransportEvent>>,
    send_text: String,
    monitor: Vec<MonitorLine>,
    pending_rx: Vec<u8>,
    pending_rx_at: Option<Instant>,
    tx_until: Option<Instant>,
    rx_until: Option<Instant>,
    status: String,
    log_enabled: bool,
    log_writer: Option<BufWriter<File>>,
    log_path: String,
    selected_shortcut_tab: usize,
    editing_shortcut: Option<ShortcutEditState>,
    renaming_tab: Option<usize>,
    rename_text: String,
    tokio_handle: tokio::runtime::Handle,
    egui_ctx: egui::Context,
    app_command_tx: mpsc::Sender<AppCommand>,
    app_command_rx: Option<mpsc::Receiver<AppCommand>>,
    mcp_task: Option<tokio::task::JoinHandle<()>>,
    mcp_running_port: Option<u16>,
    update_tx: mpsc::Sender<UpdaterMessage>,
    update_rx: Option<mpsc::Receiver<UpdaterMessage>>,
    pending_update: Option<PendingUpdate>,
    update_in_progress: bool,
    update_error: Option<String>,
}

impl SerialTermApp {
    fn new(cc: &eframe::CreationContext<'_>, tokio_handle: tokio::runtime::Handle) -> Self {
        // 다크 팔레트와 간격 리듬(8px 그리드)을 한 번에 적용한다.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = APP_BACK;
        visuals.window_fill = PANEL_BACK;
        visuals.extreme_bg_color = FIELD_BACK;
        visuals.override_text_color = Some(TEXT_MAIN);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, ACCENT_TEXT);
        // 입력 위젯의 기본 채움/테두리를 다크 톤으로 맞춘다.
        for widget in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
            &mut visuals.widgets.noninteractive,
        ] {
            widget.bg_stroke = Stroke::new(1.0, PANEL_BORDER);
        }
        visuals.widgets.inactive.bg_fill = FIELD_BACK;
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(35, 44, 56);
        visuals.widgets.active.bg_fill = Color32::from_rgb(27, 37, 49);
        visuals.widgets.open.bg_fill = Color32::from_rgb(27, 37, 49);
        visuals.widgets.noninteractive.bg_fill = PANEL_BACK;

        // 시스템 테마와 무관하게 두 테마 슬롯 모두에 같은 다크 스타일을 적용한다.
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            cc.egui_ctx.style_mut_of(theme, |style| {
                style.visuals = visuals.clone();
                style.spacing.item_spacing = egui::vec2(8.0, 6.0);
                style.spacing.button_padding = egui::vec2(10.0, 5.0);
            });
        }

        let mut settings = AppSettings::load();

        // 지원하지 않는 패리티/스톱 비트 값이 있으면 보정 여부를 앱 시작 시 알린다.
        let unsupported_serial = !PARITY_OPTIONS.contains(&settings.serial_parity.as_str())
            || !STOP_BITS_OPTIONS.contains(&settings.serial_stop_bits.as_str());

        // 목록에 없는 값이 저장되어 있으면 기본값으로 보정한다.
        ensure_in_list(&mut settings.baud_rate, &BAUD_RATES, "115200");
        ensure_in_list(&mut settings.serial_data_bits, &DATA_BITS_OPTIONS, "8");
        ensure_in_list(&mut settings.serial_parity, &PARITY_OPTIONS, "None");
        ensure_in_list(&mut settings.serial_stop_bits, &STOP_BITS_OPTIONS, "1");
        ensure_in_list(&mut settings.send_format, &SEND_FORMATS, "ASCII");
        ensure_in_list(&mut settings.receive_view, &RECEIVE_VIEWS, "ASCII + HEX");

        // 저장된 모드 문자열에서 탭/역할을 복원한다.
        let (tab, tcp_role) = match settings.mode.as_str() {
            "TCP Server" => (ConnectionTab::Tcp, TcpRole::Server),
            "TCP Client" => (ConnectionTab::Tcp, TcpRole::Client),
            "UDP" => (ConnectionTab::Udp, TcpRole::Client),
            _ => (ConnectionTab::Serial, TcpRole::Client),
        };

        let (app_command_tx, app_command_rx) = mpsc::channel();
        let (update_tx, update_rx) = mpsc::channel();
        let mut app = SerialTermApp {
            settings,
            tab,
            tcp_role,
            serial_ports: Vec::new(),
            connection: None,
            event_rx: None,
            send_text: String::new(),
            monitor: Vec::new(),
            pending_rx: Vec::new(),
            pending_rx_at: None,
            tx_until: None,
            rx_until: None,
            status: format!("{}  Ready", Local::now().format("%H:%M:%S")),
            log_enabled: false,
            log_writer: None,
            log_path: String::new(),
            selected_shortcut_tab: 0,
            editing_shortcut: None,
            renaming_tab: None,
            rename_text: String::new(),
            tokio_handle,
            egui_ctx: cc.egui_ctx.clone(),
            app_command_tx,
            app_command_rx: Some(app_command_rx),
            mcp_task: None,
            mcp_running_port: None,
            update_tx,
            update_rx: Some(update_rx),
            pending_update: None,
            update_in_progress: false,
            update_error: None,
        };
        app.refresh_serial_ports();
        if app.settings.mcp_enabled {
            if let Err(e) = app.start_mcp_server() {
                app.set_status(&e);
            }
        }
        if unsupported_serial {
            app.set_status("지원하지 않는 패리티/스톱 비트 설정이 있어 기본값으로 변경했습니다.");
        }
        if let Ok(exe) = std::env::current_exe() {
            updater::cleanup_stale_files(&exe);
        }
        if app.settings.update_enabled {
            app.start_update_check(false);
        }
        app
    }

    /// 현재 탭/역할에 해당하는 모드 문자열
    fn current_mode(&self) -> &'static str {
        match self.tab {
            ConnectionTab::Serial => "Serial",
            ConnectionTab::Udp => "UDP",
            ConnectionTab::Tcp => match self.tcp_role {
                TcpRole::Client => "TCP Client",
                TcpRole::Server => "TCP Server",
            },
        }
    }

    /// 상태 칩에 표시할 연결 상세 (예: "Serial · COM5", "TCP Client · 127.0.0.1:5000")
    fn connection_detail(&self) -> String {
        match self.current_mode() {
            "Serial" => {
                if self.settings.serial_port.is_empty() {
                    "Serial".to_string()
                } else {
                    format!("Serial · {}", self.settings.serial_port)
                }
            }
            "TCP Client" => format!(
                "TCP Client · {}:{}",
                self.settings.host.trim(),
                self.settings.remote_port
            ),
            "TCP Server" => format!("TCP Server · :{}", self.settings.local_port),
            _ => format!(
                "UDP · {}:{} → :{}",
                self.settings.host.trim(),
                self.settings.remote_port,
                self.settings.local_port
            ),
        }
    }

    /// 현재 UI 상태를 설정 파일에 저장한다. 실패 시 상태 메시지를 표시한다.
    fn save_settings(&mut self) {
        if let Err(e) = self.persist_settings() {
            self.set_status(&e);
        }
    }

    /// 모드 문자열을 동기화하고 설정을 저장한다.
    fn persist_settings(&mut self) -> Result<(), String> {
        self.settings.mode = self.current_mode().to_string();
        self.settings.save()
    }

    fn set_status(&mut self, message: &str) {
        self.status = format!("{}  {}", Local::now().format("%H:%M:%S"), message);
    }

    /// 시리얼 포트 목록을 새로고침한다 (이전 선택 유지).
    fn refresh_serial_ports(&mut self) {
        let current = self.settings.serial_port.clone();
        self.serial_ports = transport::available_serial_ports();
        if !current.is_empty() && self.serial_ports.contains(&current) {
            self.settings.serial_port = current;
        } else if let Some(first) = self.serial_ports.first() {
            self.settings.serial_port = first.clone();
        } else {
            self.settings.serial_port = String::new();
        }
    }

    fn toggle_connection(&mut self) {
        if self.connection.is_some() {
            self.close_transport();
        } else {
            let _ = self.connect();
        }
    }

    /// 현재 설정으로 연결한다. 실패 시 상태 메시지를 표시하고 오류를 반환한다.
    fn connect(&mut self) -> Result<(), String> {
        if self.connection.is_some() {
            return Err("이미 연결되어 있습니다.".to_string());
        }

        self.save_settings();
        let (tx, rx) = mpsc::channel();
        let result: Result<Connection, String> = match self.current_mode() {
            "Serial" => {
                if self.settings.serial_port.is_empty() {
                    Err("Select a serial port.".to_string())
                } else {
                    transport::open_serial(
                        &self.settings.serial_port.clone(),
                        self.settings.baud_rate.parse().unwrap_or(115200),
                        self.settings.serial_data_bits.parse().unwrap_or(8),
                        &self.settings.serial_parity.clone(),
                        &self.settings.serial_stop_bits.clone(),
                        tx,
                    )
                }
            }
            "TCP Client" => transport::open_tcp_client(
                self.settings.host.trim(),
                self.settings.remote_port,
                tx,
            ),
            "TCP Server" => transport::open_tcp_server(self.settings.local_port, tx),
            _ => transport::open_udp(
                self.settings.local_port,
                self.settings.host.trim(),
                self.settings.remote_port,
                tx,
            ),
        };

        match result {
            Ok(connection) => {
                self.event_rx = Some(rx);
                self.connection = Some(connection);
                let mode = self.current_mode().to_string();
                self.set_status(&format!("Connected: {mode}"));
                self.append_monitor("OPEN", None);
                Ok(())
            }
            Err(e) => {
                self.set_status(&e);
                Err(e)
            }
        }
    }

    fn close_transport(&mut self) {
        self.flush_pending_rx();
        if let Some(mut connection) = self.connection.take() {
            connection.close();
        }
        self.event_rx = None;
        self.set_status("Disconnected");
        self.append_monitor("CLOSE", None);
    }

    /// 종료 시 호출 (상태 메시지 출력을 제외한 닫기 처리)
    fn close_transport_for_exit(&mut self) {
        if let Some(mut connection) = self.connection.take() {
            connection.close();
        }
        self.event_rx = None;
    }

    fn send_manual(&mut self) {
        let text = self.send_text.clone();
        let format = self.settings.send_format.clone();
        self.send_data(&text, &format, "TX");
    }

    fn send_data(&mut self, text: &str, format: &str, direction: &str) {
        if let Err(e) = self.send_data_inner(text, format, direction) {
            self.set_status(&e);
        }
    }

    /// 데이터를 전송한다. 성공 시 보낸 바이트 수를 반환한다 (GUI/MCP 공용).
    fn send_data_inner(
        &mut self,
        text: &str,
        format: &str,
        direction: &str,
    ) -> Result<usize, String> {
        if self.connection.is_none() {
            return Err("Connect first.".to_string());
        }
        if format.eq_ignore_ascii_case("HEX") {
            codec::validate_hex(text)?;
        }
        let bytes = codec::parse(text, format)?;
        if bytes.is_empty() {
            return Ok(0);
        }
        let result = {
            let connection = self.connection.as_mut().unwrap();
            connection.send(&bytes)
        };
        result?;
        let sent = bytes.len();
        self.append_monitor(direction, Some(&bytes));
        Ok(sent)
    }

    fn send_shortcut(&mut self, index: usize) {
        let Some(shortcut) = self.settings.shortcuts.get(index) else {
            return;
        };
        if shortcut.data.is_empty() {
            self.begin_edit_shortcut(index);
            return;
        }
        let data = shortcut.data.clone();
        let format = shortcut.format.clone();
        let direction = format!("TX S{}", index + 1);
        self.send_data(&data, &format, &direction);
    }

    fn begin_edit_shortcut(&mut self, index: usize) {
        if let Some(shortcut) = self.settings.shortcuts.get(index).cloned() {
            self.editing_shortcut = Some(ShortcutEditState {
                index,
                name: shortcut.name,
                format: if SEND_FORMATS.contains(&shortcut.format.as_str()) {
                    shortcut.format
                } else {
                    "ASCII".to_string()
                },
                data: shortcut.data,
                error: String::new(),
            });
        }
    }

    fn copy_shortcut_to_manual_send(&mut self, data: &str, format: &str) {
        self.send_text = data.to_string();
        if SEND_FORMATS.contains(&format) {
            self.settings.send_format = format.to_string();
        }
    }

    fn append_monitor(&mut self, direction: &str, bytes: Option<&[u8]>) {
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
        let has_body = bytes.is_some_and(|b| !b.is_empty());
        let body = if has_body {
            let data = bytes.unwrap();
            match self.settings.receive_view.as_str() {
                "ASCII" => codec::to_ascii(data),
                "HEX" => codec::to_hex(data),
                _ => format!(
                    "ASCII: {}    HEX: {}",
                    codec::to_ascii(data),
                    codec::to_hex(data)
                ),
            }
        } else {
            String::new()
        };

        // TX/RX 인디케이터 점등 (250ms)
        if direction.starts_with("TX") {
            self.tx_until = Some(Instant::now() + Duration::from_millis(250));
        } else if direction.starts_with("RX") {
            self.rx_until = Some(Instant::now() + Duration::from_millis(250));
        }

        self.monitor.push(MonitorLine {
            timestamp: timestamp.clone(),
            direction: direction.to_string(),
            body: body.clone(),
        });

        let mode = self.current_mode();
        let log_line = if body.is_empty() {
            format!("[{timestamp}] [{mode}] [{direction}]")
        } else {
            format!("[{timestamp}] [{mode}] [{direction}] {body}")
        };
        self.write_log(&log_line);
    }

    fn flush_pending_rx(&mut self) {
        self.pending_rx_at = None;
        if self.pending_rx.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.pending_rx);
        self.append_monitor("RX", Some(&bytes));
    }

    /// 수신 채널 이벤트를 수집한 뒤 처리하고, 30ms 버퍼링된 수신을 모니터 줄로 합친다.
    fn poll_events(&mut self) {
        let mut events: Vec<TransportEvent> = Vec::new();
        if let Some(rx) = &self.event_rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(_) => break,
                }
            }
        }
        for event in events {
            match event {
                TransportEvent::Data(bytes) => {
                    if self.pending_rx.is_empty() {
                        self.pending_rx_at = Some(Instant::now());
                    }
                    self.pending_rx.extend_from_slice(&bytes);
                }
                TransportEvent::Status(message) => {
                    self.set_status(&message);
                }
            }
        }
        if let Some(at) = self.pending_rx_at {
            if at.elapsed() >= Duration::from_millis(30) {
                self.flush_pending_rx();
            }
        }
    }

    fn set_log_enabled(&mut self, enabled: bool) {
        if enabled {
            self.open_log();
        } else {
            self.close_log();
        }
    }

    /// 로그 폴더 (실행 파일 위치 기준 logs/)
    fn logs_dir() -> Option<std::path::PathBuf> {
        let base_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
            .or_else(|| std::env::current_dir().ok())?;
        Some(base_dir.join("logs"))
    }

    fn open_log(&mut self) {
        let Some(logs_dir) = Self::logs_dir() else {
            self.log_enabled = false;
            self.set_status("로그 폴더를 찾을 수 없습니다.");
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&logs_dir) {
            self.log_enabled = false;
            self.set_status(&format!("Log Error: {e}"));
            return;
        }
        let file_name = format!("{}.log", Local::now().format("%Y%m%d_%H%M%S"));
        let path = logs_dir.join(file_name);
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(file) => {
                self.log_writer = Some(BufWriter::new(file));
                self.log_path = path.to_string_lossy().to_string();
                self.log_enabled = true;
            }
            Err(e) => {
                self.log_enabled = false;
                self.set_status(&format!("Log Error: {e}"));
            }
        }
    }

    fn close_log(&mut self) {
        if let Some(mut writer) = self.log_writer.take() {
            let _ = writer.flush();
        }
        self.log_enabled = false;
    }

    fn write_log(&mut self, line: &str) {
        if let Some(writer) = self.log_writer.as_mut() {
            let _ = writeln!(writer, "{line}");
            let _ = writer.flush();
        }
    }

    // ---------- MCP 서버 ----------

    /// MCP 서버를 시작한다 (127.0.0.1:{mcp_port}/mcp).
    fn start_mcp_server(&mut self) -> Result<(), String> {
        if self.mcp_task.is_some() {
            return Ok(());
        }
        let port = self.settings.mcp_port;
        let listener = std::net::TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("MCP 서버 포트 {port} 열기 실패: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("MCP 서버 설정 실패: {e}"))?;
        let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let sender = self.app_command_tx.clone();
        let wake_ctx = self.egui_ctx.clone();
        let task = self
            .tokio_handle
            .spawn(mcp_server::serve(listener, sender, wake_ctx));
        self.mcp_task = Some(task);
        self.mcp_running_port = Some(bound_port);
        Ok(())
    }

    /// MCP 서버를 중지한다.
    fn stop_mcp_server(&mut self) {
        if let Some(task) = self.mcp_task.take() {
            task.abort();
        }
        self.mcp_running_port = None;
    }

    /// MCP 명령 채널을 비운다.
    fn poll_commands(&mut self) {
        let mut commands: Vec<AppCommand> = Vec::new();
        if let Some(rx) = &self.app_command_rx {
            loop {
                match rx.try_recv() {
                    Ok(command) => commands.push(command),
                    Err(_) => break,
                }
            }
        }
        for command in commands {
            let (reply, result) = self.execute_command(command);
            let _ = reply.send(result);
        }
    }

    /// MCP 명령 하나를 실행하고 결과 JSON을 만든다.
    fn execute_command(&mut self, command: AppCommand) -> (Reply, Result<Value, String>) {
        match command {
            AppCommand::GetStatus { reply } => (reply, Ok(self.status_json())),
            AppCommand::ListSerialPorts { reply } => {
                self.refresh_serial_ports();
                (reply, Ok(json!({ "ports": self.serial_ports })))
            }
            AppCommand::SetSerialSettings {
                port,
                baud_rate,
                data_bits,
                parity,
                stop_bits,
                reply,
            } => {
                if self.connection.is_some() {
                    return (reply, Err(ERR_SETTINGS_LOCKED.to_string()));
                }
                // 전부 검증한 뒤 적용한다 (부분 적용 방지).
                if let Err(e) = ensure_option_in(&baud_rate, &BAUD_RATES, "baud_rate") {
                    return (reply, Err(e));
                }
                if let Err(e) = ensure_option_in(&data_bits, &DATA_BITS_OPTIONS, "data_bits") {
                    return (reply, Err(e));
                }
                if let Err(e) = ensure_option_in(&parity, &PARITY_OPTIONS, "parity") {
                    return (reply, Err(e));
                }
                if let Err(e) = ensure_option_in(&stop_bits, &STOP_BITS_OPTIONS, "stop_bits") {
                    return (reply, Err(e));
                }
                if let Some(v) = port {
                    self.settings.serial_port = v;
                }
                if let Some(v) = baud_rate {
                    self.settings.baud_rate = v;
                }
                if let Some(v) = data_bits {
                    self.settings.serial_data_bits = v;
                }
                if let Some(v) = parity {
                    self.settings.serial_parity = v;
                }
                if let Some(v) = stop_bits {
                    self.settings.serial_stop_bits = v;
                }
                match self.persist_settings() {
                    Ok(()) => (reply, Ok(self.settings_json())),
                    Err(e) => (reply, Err(e)),
                }
            }
            AppCommand::SetNetworkSettings {
                role,
                host,
                remote_port,
                local_port,
                reply,
            } => {
                if self.connection.is_some() {
                    return (reply, Err(ERR_SETTINGS_LOCKED.to_string()));
                }
                // 전부 검증한 뒤 적용한다 (부분 적용 방지).
                let new_role = match &role {
                    None => None,
                    Some(v) if v.eq_ignore_ascii_case("client") => Some(TcpRole::Client),
                    Some(v) if v.eq_ignore_ascii_case("server") => Some(TcpRole::Server),
                    Some(v) => {
                        return (
                            reply,
                            Err(format!("지원하지 않는 role: {v} (Client/Server)")),
                        );
                    }
                };
                let new_host = match &host {
                    None => None,
                    Some(v) if v.trim().is_empty() => {
                        return (reply, Err("host가 비어 있습니다.".to_string()));
                    }
                    Some(v) => Some(v.trim().to_string()),
                };
                if remote_port == Some(0) {
                    return (reply, Err("remote_port는 1~65535여야 합니다.".to_string()));
                }
                if local_port == Some(0) {
                    return (reply, Err("local_port는 1~65535여야 합니다.".to_string()));
                }
                if let Some(role_value) = new_role {
                    self.tab = ConnectionTab::Tcp;
                    self.tcp_role = role_value;
                }
                if let Some(v) = new_host {
                    self.settings.host = v;
                }
                if let Some(v) = remote_port {
                    self.settings.remote_port = v;
                }
                if let Some(v) = local_port {
                    self.settings.local_port = v;
                }
                match self.persist_settings() {
                    Ok(()) => (reply, Ok(self.settings_json())),
                    Err(e) => (reply, Err(e)),
                }
            }
            AppCommand::SetMode { mode, reply } => {
                if self.connection.is_some() {
                    return (reply, Err(ERR_SETTINGS_LOCKED.to_string()));
                }
                let normalized = mode.trim().to_lowercase();
                match normalized.as_str() {
                    "serial" => self.tab = ConnectionTab::Serial,
                    "tcp" => self.tab = ConnectionTab::Tcp,
                    "tcp client" => {
                        self.tab = ConnectionTab::Tcp;
                        self.tcp_role = TcpRole::Client;
                    }
                    "tcp server" => {
                        self.tab = ConnectionTab::Tcp;
                        self.tcp_role = TcpRole::Server;
                    }
                    "udp" => self.tab = ConnectionTab::Udp,
                    _ => {
                        return (
                            reply,
                            Err(format!(
                                "지원하지 않는 mode: {mode} (Serial/TCP/TCP Client/TCP Server/UDP)"
                            )),
                        );
                    }
                }
                match self.persist_settings() {
                    Ok(()) => (reply, Ok(self.settings_json())),
                    Err(e) => (reply, Err(e)),
                }
            }
            AppCommand::Connect { reply } => {
                let result = self.connect().map(|_| {
                    json!({
                        "connected": true,
                        "mode": self.current_mode(),
                        "detail": self.connection_detail(),
                    })
                });
                (reply, result)
            }
            AppCommand::Disconnect { reply } => {
                if self.connection.is_none() {
                    (reply, Err("연결되어 있지 않습니다.".to_string()))
                } else {
                    self.close_transport();
                    (reply, Ok(json!({ "connected": false })))
                }
            }
            AppCommand::Send {
                data,
                format,
                reply,
            } => {
                let normalized = if format.eq_ignore_ascii_case("HEX") {
                    "HEX"
                } else if format.eq_ignore_ascii_case("ASCII") {
                    "ASCII"
                } else {
                    return (
                        reply,
                        Err(format!("지원하지 않는 전송 형식: {format} (ASCII/HEX)")),
                    );
                };
                match self.send_data_inner(&data, normalized, "TX") {
                    Ok(0) => (reply, Err("전송할 데이터가 없습니다.".to_string())),
                    Ok(sent) => (
                        reply,
                        Ok(json!({ "sent_bytes": sent, "format": normalized, "direction": "TX" })),
                    ),
                    Err(e) => (reply, Err(e)),
                }
            }
            AppCommand::ReadMonitor {
                limit,
                direction,
                reply,
            } => {
                self.flush_pending_rx();
                let filter = direction.as_deref().map(|d| d.to_uppercase());
                let filtered: Vec<&MonitorLine> = self
                    .monitor
                    .iter()
                    .filter(|line| match &filter {
                        Some(prefix) => line.direction.starts_with(prefix.as_str()),
                        None => true,
                    })
                    .collect();
                let total = filtered.len();
                let start = tail_start(total, limit);
                let lines: Vec<Value> = filtered[start..]
                    .iter()
                    .map(|line| {
                        json!({
                            "timestamp": line.timestamp,
                            "direction": line.direction,
                            "body": line.body,
                        })
                    })
                    .collect();
                (reply, Ok(json!({ "lines": lines, "total": total })))
            }
            AppCommand::ClearMonitor { reply } => {
                self.pending_rx.clear();
                self.pending_rx_at = None;
                self.monitor.clear();
                (reply, Ok(json!({ "cleared": true })))
            }
            AppCommand::SetViewSettings {
                send_format,
                receive_view,
                reply,
            } => {
                // 전부 검증한 뒤 적용한다 (부분 적용 방지).
                if let Err(e) = ensure_option_in(&send_format, &SEND_FORMATS, "send_format") {
                    return (reply, Err(e));
                }
                if let Err(e) = ensure_option_in(&receive_view, &RECEIVE_VIEWS, "receive_view") {
                    return (reply, Err(e));
                }
                if let Some(v) = send_format {
                    self.settings.send_format = v;
                }
                if let Some(v) = receive_view {
                    self.settings.receive_view = v;
                }
                match self.persist_settings() {
                    Ok(()) => (reply, Ok(self.settings_json())),
                    Err(e) => (reply, Err(e)),
                }
            }
            AppCommand::SetLogEnabled { enabled, reply } => {
                self.set_log_enabled(enabled);
                if enabled && !self.log_enabled {
                    (
                        reply,
                        Err("로그 파일을 열지 못했습니다. 상태 메시지를 확인하세요.".to_string()),
                    )
                } else {
                    (
                        reply,
                        Ok(json!({ "log_enabled": self.log_enabled, "log_path": self.log_path })),
                    )
                }
            }
            AppCommand::ReadLogFile {
                lines,
                file,
                reply,
            } => {
                // 파일 지정 시 logs 폴더 기준, 생략 시 현재 세션 로그를 읽는다.
                let path: std::path::PathBuf = match &file {
                    Some(name) => {
                        let Some(file_name) = std::path::Path::new(name).file_name() else {
                            return (reply, Err(format!("잘못된 파일 이름입니다: {name}")));
                        };
                        match Self::logs_dir() {
                            Some(dir) => dir.join(file_name),
                            None => {
                                return (
                                    reply,
                                    Err("로그 폴더를 찾을 수 없습니다.".to_string()),
                                );
                            }
                        }
                    }
                    None => {
                        if self.log_path.is_empty() {
                            return (
                                reply,
                                Err("로그가 활성화되어 있지 않습니다. set_log_enabled로 켤 수 있습니다.".to_string()),
                            );
                        }
                        std::path::PathBuf::from(&self.log_path)
                    }
                };
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        let all: Vec<&str> = text.lines().collect();
                        let start = tail_start(all.len(), lines);
                        let tail: Vec<&str> = all[start..].to_vec();
                        (
                            reply,
                            Ok(json!({ "path": path.to_string_lossy(), "lines": tail })),
                        )
                    }
                    Err(e) => (reply, Err(format!("로그 파일 읽기 실패: {e}"))),
                }
            }
            AppCommand::ListLogFiles { reply } => {
                let files: Vec<Value> = Self::logs_dir()
                    .and_then(|dir| std::fs::read_dir(dir).ok())
                    .map(|entries| {
                        let mut items: Vec<Value> = entries
                            .flatten()
                            .filter_map(|entry| {
                                let metadata = entry.metadata().ok()?;
                                if !metadata.is_file() {
                                    return None;
                                }
                                let name = entry.file_name().to_string_lossy().to_string();
                                if !name.ends_with(".log") {
                                    return None;
                                }
                                let modified = metadata
                                    .modified()
                                    .ok()
                                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                    .map(|d| d.as_secs());
                                Some(json!({
                                    "name": name,
                                    "size_bytes": metadata.len(),
                                    "modified_epoch_secs": modified,
                                }))
                            })
                            .collect();
                        items.sort_by(|a, b| {
                            b["name"]
                                .as_str()
                                .unwrap_or_default()
                                .cmp(a["name"].as_str().unwrap_or_default())
                        });
                        items
                    })
                    .unwrap_or_default();
                (reply, Ok(json!({ "files": files })))
            }
            AppCommand::ListShortcuts { group, reply } => match group {
                Some(g) => {
                    if g >= SHORTCUT_GROUP_COUNT {
                        return (reply, Err(format!("지원하지 않는 그룹 번호: {g} (0~9)")));
                    }
                    let base = g * SHORTCUTS_PER_GROUP;
                    let slots: Vec<Value> = (base..base + SHORTCUTS_PER_GROUP)
                        .filter_map(|i| self.settings.shortcuts.get(i).map(|s| shortcut_json(i, s)))
                        .collect();
                    (
                        reply,
                        Ok(json!({
                            "group": g,
                            "group_name": self.settings.shortcut_tab_names.get(g),
                            "shortcuts": slots,
                        })),
                    )
                }
                None => {
                    let slots: Vec<Value> = self
                        .settings
                        .shortcuts
                        .iter()
                        .enumerate()
                        .map(|(i, s)| shortcut_json(i, s))
                        .collect();
                    (
                        reply,
                        Ok(json!({
                            "groups": self.settings.shortcut_tab_names.clone(),
                            "shortcuts": slots,
                        })),
                    )
                }
            },
            AppCommand::SendShortcut { index, reply } => {
                if index >= self.settings.shortcuts.len() {
                    return (
                        reply,
                        Err(format!(
                            "지원하지 않는 단축 버튼 번호: {index} (0~{})",
                            self.settings.shortcuts.len().saturating_sub(1)
                        )),
                    );
                }
                let shortcut = self.settings.shortcuts[index].clone();
                if shortcut.data.is_empty() {
                    return (
                        reply,
                        Err(format!("단축 버튼 S{}에 데이터가 없습니다.", index + 1)),
                    );
                }
                let direction = format!("TX S{}", index + 1);
                match self.send_data_inner(&shortcut.data, &shortcut.format, &direction) {
                    Ok(sent) => (
                        reply,
                        Ok(json!({ "sent_bytes": sent, "index": index, "direction": direction })),
                    ),
                    Err(e) => (reply, Err(e)),
                }
            }
            AppCommand::SetShortcut {
                index,
                name,
                format,
                data,
                reply,
            } => {
                if index >= self.settings.shortcuts.len() {
                    return (
                        reply,
                        Err(format!(
                            "지원하지 않는 단축 버튼 번호: {index} (0~{})",
                            self.settings.shortcuts.len().saturating_sub(1)
                        )),
                    );
                }
                let current = self.settings.shortcuts[index].clone();
                let new_format_raw = format.unwrap_or_else(|| current.format.clone());
                let new_format = if new_format_raw.eq_ignore_ascii_case("HEX") {
                    "HEX".to_string()
                } else if new_format_raw.eq_ignore_ascii_case("ASCII") {
                    "ASCII".to_string()
                } else {
                    return (
                        reply,
                        Err(format!("지원하지 않는 형식: {new_format_raw} (ASCII/HEX)")),
                    );
                };
                let new_data = data.unwrap_or(current.data);
                if let Err(e) = codec::parse(&new_data, &new_format) {
                    return (reply, Err(e));
                }
                if let Some(v) = name {
                    let trimmed = v.trim();
                    if trimmed.is_empty() {
                        return (reply, Err("name이 비어 있습니다.".to_string()));
                    }
                    self.settings.shortcuts[index].name = trimmed.to_string();
                }
                self.settings.shortcuts[index].format = new_format;
                self.settings.shortcuts[index].data = new_data;
                if let Err(e) = self.persist_settings() {
                    return (reply, Err(e));
                }
                (
                    reply,
                    Ok(shortcut_json(index, &self.settings.shortcuts[index])),
                )
            }
            AppCommand::RenameShortcutGroup { group, name, reply } => {
                if group >= SHORTCUT_GROUP_COUNT {
                    return (reply, Err(format!("지원하지 않는 그룹 번호: {group} (0~9)")));
                }
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return (reply, Err("name이 비어 있습니다.".to_string()));
                }
                if let Some(slot) = self.settings.shortcut_tab_names.get_mut(group) {
                    *slot = trimmed.to_string();
                }
                if let Err(e) = self.persist_settings() {
                    return (reply, Err(e));
                }
                (reply, Ok(json!({ "group": group, "name": trimmed })))
            }
        }
    }

    /// 전체 상태 스냅샷 JSON
    fn status_json(&self) -> Value {
        json!({
            "connected": self.connection.is_some(),
            "mode": self.current_mode(),
            "settings": self.settings_json(),
            "log_enabled": self.log_enabled,
            "log_path": self.log_path,
            "monitor_lines": self.monitor.len(),
            "status_message": self.status,
            "mcp": {
                "running": self.mcp_task.is_some(),
                "port": self.mcp_running_port,
                "configured_port": self.settings.mcp_port,
                "enabled": self.settings.mcp_enabled,
            },
        })
    }

    /// 연결 관련 설정 JSON
    fn settings_json(&self) -> Value {
        json!({
            "mode": self.current_mode(),
            "tab": match self.tab {
                ConnectionTab::Serial => "Serial",
                ConnectionTab::Tcp => "TCP",
                ConnectionTab::Udp => "UDP",
            },
            "tcp_role": match self.tcp_role {
                TcpRole::Client => "Client",
                TcpRole::Server => "Server",
            },
            "serial_port": self.settings.serial_port,
            "baud_rate": self.settings.baud_rate,
            "data_bits": self.settings.serial_data_bits,
            "parity": self.settings.serial_parity,
            "stop_bits": self.settings.serial_stop_bits,
            "host": self.settings.host,
            "remote_port": self.settings.remote_port,
            "local_port": self.settings.local_port,
            "send_format": self.settings.send_format,
            "receive_view": self.settings.receive_view,
        })
    }

    // ---------- 자동 업데이트 ----------

    /// 릴리스 확인 스레드를 시작한다.
    fn start_update_check(&mut self, manual: bool) {
        let tx = self.update_tx.clone();
        std::thread::spawn(move || {
            let result = updater::check_latest();
            let _ = tx.send(UpdaterMessage::CheckFinished { manual, result });
        });
        if manual {
            self.set_status("업데이트 확인 중...");
        }
    }

    /// 자산 다운로드를 시작한다.
    fn start_update_download(&mut self) {
        let Some(pending) = &self.pending_update else {
            return;
        };
        if self.update_in_progress {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            self.update_error = Some("실행 파일 경로를 찾을 수 없습니다.".to_string());
            return;
        };
        let dest = updater::download_target_path(&exe);
        let url = pending.asset_url.clone();
        let tx = self.update_tx.clone();
        self.update_in_progress = true;
        self.update_error = None;
        std::thread::spawn(move || match updater::download_asset(&url, &dest) {
            Ok(()) => {
                let _ = tx.send(UpdaterMessage::DownloadFinished { path: dest });
            }
            Err(error) => {
                let _ = tx.send(UpdaterMessage::DownloadFailed { error });
            }
        });
    }

    /// 업데이트 스레드 메시지를 처리한다.
    fn poll_updates(&mut self) {
        let mut messages: Vec<UpdaterMessage> = Vec::new();
        if let Some(rx) = &self.update_rx {
            loop {
                match rx.try_recv() {
                    Ok(message) => messages.push(message),
                    Err(_) => break,
                }
            }
        }
        for message in messages {
            match message {
                UpdaterMessage::CheckFinished { manual, result } => match result {
                    Ok(Some(info)) => {
                        self.pending_update = Some(PendingUpdate {
                            tag: info.tag,
                            name: info.name,
                            notes: info.body,
                            asset_url: info.asset_url,
                        });
                        self.update_error = None;
                    }
                    Ok(None) => {
                        if manual {
                            let version = updater::current_version();
                            self.set_status(&format!("최신 버전입니다 (v{version})."));
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.set_status(&format!("업데이트 확인 실패: {e}"));
                        }
                    }
                },
                UpdaterMessage::DownloadFinished { path } => {
                    self.install_downloaded_update(&path);
                }
                UpdaterMessage::DownloadFailed { error } => {
                    self.update_in_progress = false;
                    self.update_error = Some(error);
                }
            }
        }
    }

    /// 다운로드한 실행 파일로 교체하고 새 버전으로 재시작한다.
    fn install_downloaded_update(&mut self, downloaded: &std::path::Path) {
        let Ok(exe) = std::env::current_exe() else {
            self.update_in_progress = false;
            self.update_error = Some("실행 파일 경로를 찾을 수 없습니다.".to_string());
            return;
        };
        match updater::replace_executable(&exe, downloaded) {
            Ok(new_exe) => {
                self.save_settings();
                self.stop_mcp_server();
                let _ = std::process::Command::new(&new_exe).spawn();
                std::process::exit(0);
            }
            Err(e) => {
                self.update_in_progress = false;
                self.update_error = Some(e);
            }
        }
    }

    /// 새 버전 안내 다이얼로그를 표시한다.
    fn show_update_dialog(&mut self, ctx: &egui::Context) {
        if self.pending_update.is_none() {
            return;
        }
        let mut open = true;
        let mut start_download = false;
        let mut dismiss = false;
        {
            let pending = self.pending_update.as_ref().unwrap();
            let title = if pending.name.is_empty() {
                format!("새 버전 사용 가능: {}", pending.tag)
            } else {
                pending.name.clone()
            };
            egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(480.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    let pending = self.pending_update.as_ref().unwrap();
                    ui.label(RichText::new(format!(
                        "새 버전 {} 을(를) 사용할 수 있습니다. (현재 버전 {})",
                        pending.tag,
                        updater::current_version()
                    )));
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            let notes = if pending.notes.trim().is_empty() {
                                "릴리스 노트가 없습니다.".to_string()
                            } else {
                                pending.notes.clone()
                            };
                            ui.label(RichText::new(notes).monospace().size(12.0));
                        });
                    if let Some(error) = &self.update_error {
                        ui.label(RichText::new(error).color(RX_RED));
                    }
                    if self.update_in_progress {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("업데이트 다운로드 중...");
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .add_enabled(
                                        !self.update_in_progress,
                                        egui::Button::new(
                                            RichText::new("나중에").color(TEXT_MAIN),
                                        )
                                        .fill(FIELD_BACK),
                                    )
                                    .clicked()
                                {
                                    dismiss = true;
                                }
                                if ui
                                    .add_enabled(
                                        !self.update_in_progress,
                                        egui::Button::new(
                                            RichText::new("업데이트 다운로드 및 설치")
                                                .color(ACCENT_TEXT)
                                                .strong(),
                                        )
                                        .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    start_download = true;
                                }
                            },
                        );
                    });
                });
        }
        if start_download {
            self.start_update_download();
        }
        if (dismiss || !open) && !self.update_in_progress {
            self.pending_update = None;
            self.update_error = None;
        }
    }

    // ---------- UI 섹션 ----------

    fn connection_section(&mut self, ui: &mut Ui) {
        let connected = self.connection.is_some();
        section_frame().show(ui, |ui| {
            // 제목 행 + 연결 상태 칩
            ui.horizontal(|ui| {
                section_header(ui, "Connection", "Select a transport and connect.");
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let (dot, text_color) = if connected {
                            ("●", ACCENT)
                        } else {
                            ("●", TEXT_DIM)
                        };
                        let detail = self.connection_detail();
                        let label = if connected {
                            format!("연결됨 · {detail}")
                        } else {
                            "미연결".to_string()
                        };
                        ui.label(RichText::new(label).color(text_color).size(12.0));
                        ui.label(RichText::new(dot).color(text_color).size(10.0));
                    },
                );
            });

            // 전송 방식 탭 (세그먼티드 컨트롤)
            ui.horizontal(|ui| {
                let tabs = [
                    (ConnectionTab::Serial, "Serial"),
                    (ConnectionTab::Tcp, "TCP"),
                    (ConnectionTab::Udp, "UDP"),
                ];
                for (tab, label) in tabs {
                    let selected = self.tab == tab;
                    let fill = if selected { ACCENT } else { FIELD_BACK };
                    let text_color = if selected { ACCENT_TEXT } else { TEXT_MAIN };
                    let response = ui.add_enabled(
                        !connected,
                        egui::Button::new(RichText::new(label).color(text_color).strong())
                            .fill(fill)
                            .min_size(egui::vec2(72.0, 26.0)),
                    );
                    if response.clicked() {
                        self.tab = tab;
                    }
                }
            });

            ui.horizontal(|ui| {
                match self.tab {
                    ConnectionTab::Serial => {
                        ui.label(muted_label("Port"));
                        let ports = self.serial_ports.clone();
                        ui.scope(|ui| {
                            if connected {
                                ui.disable();
                            }
                            let _ = egui::ComboBox::from_id_salt("serial_port")
                                .selected_text(self.settings.serial_port.clone())
                                .show_ui(ui, |ui| {
                                    for port in &ports {
                                        ui.selectable_value(
                                            &mut self.settings.serial_port,
                                            port.clone(),
                                            port.clone(),
                                        );
                                    }
                                });
                        });
                        if ui
                            .add_enabled(!connected, egui::Button::new("Refresh"))
                            .clicked()
                        {
                            self.refresh_serial_ports();
                        }
                        combo(ui, "baud", "Baud", &mut self.settings.baud_rate, &BAUD_RATES, !connected);
                        combo(ui, "data_bits", "Data", &mut self.settings.serial_data_bits, &DATA_BITS_OPTIONS, !connected);
                        combo(ui, "parity", "Parity", &mut self.settings.serial_parity, &PARITY_OPTIONS, !connected);
                        combo(ui, "stop_bits", "Stop", &mut self.settings.serial_stop_bits, &STOP_BITS_OPTIONS, !connected);
                    }
                    ConnectionTab::Tcp => {
                        ui.label(muted_label("Role"));
                        let role_text = match self.tcp_role {
                            TcpRole::Client => "Client",
                            TcpRole::Server => "Server",
                        };
                        ui.scope(|ui| {
                            if connected {
                                ui.disable();
                            }
                            let _ = egui::ComboBox::from_id_salt("tcp_role")
                                .selected_text(role_text)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(self.tcp_role == TcpRole::Client, "Client")
                                        .clicked()
                                    {
                                        self.tcp_role = TcpRole::Client;
                                    }
                                    if ui
                                        .selectable_label(self.tcp_role == TcpRole::Server, "Server")
                                        .clicked()
                                    {
                                        self.tcp_role = TcpRole::Server;
                                    }
                                });
                        });
                        let is_client = self.tcp_role == TcpRole::Client;
                        ui.label(muted_label("Host"));
                        ui.add_enabled(
                            !connected && is_client,
                            egui::TextEdit::singleline(&mut self.settings.host)
                                .desired_width(140.0),
                        );
                        ui.label(muted_label("Remote"));
                        ui.add_enabled(
                            !connected && is_client,
                            egui::DragValue::new(&mut self.settings.remote_port)
                                .range(1..=65535),
                        );
                        ui.label(muted_label("Local"));
                        ui.add_enabled(
                            !connected && !is_client,
                            egui::DragValue::new(&mut self.settings.local_port)
                                .range(1..=65535),
                        );
                    }
                    ConnectionTab::Udp => {
                        ui.label(muted_label("Host"));
                        ui.add_enabled(
                            !connected,
                            egui::TextEdit::singleline(&mut self.settings.host)
                                .desired_width(140.0),
                        );
                        ui.label(muted_label("Remote"));
                        ui.add_enabled(
                            !connected,
                            egui::DragValue::new(&mut self.settings.remote_port)
                                .range(1..=65535),
                        );
                        ui.label(muted_label("Local"));
                        ui.add_enabled(
                            !connected,
                            egui::DragValue::new(&mut self.settings.local_port)
                                .range(1..=65535),
                        );
                    }
                }

                // 로그 체크박스 (변경 시 파일 열기/닫기)
                let mut log_checked = self.log_enabled;
                if ui.checkbox(&mut log_checked, "Log").changed() {
                    self.set_log_enabled(log_checked);
                }

                let (button_text, fill, text_color) = if connected {
                    ("Disconnect", RX_RED, Color32::WHITE)
                } else {
                    ("Connect", ACCENT, ACCENT_TEXT)
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(button_text).color(text_color).strong(),
                        )
                        .fill(fill)
                        .min_size(egui::vec2(96.0, 28.0)),
                    )
                    .clicked()
                {
                    self.toggle_connection();
                }
            });
        });
    }

    fn monitor_section(&mut self, ui: &mut Ui) {
        section_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                section_header(ui, "Live Monitor", "Timestamped RX/TX stream.");
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        indicator(
                            ui,
                            "RX",
                            RX_RED,
                            self.rx_until.is_some_and(|t| Instant::now() < t),
                        );
                        indicator(
                            ui,
                            "TX",
                            ACCENT,
                            self.tx_until.is_some_and(|t| Instant::now() < t),
                        );
                    },
                );
            });

            ui.horizontal(|ui| {
                ui.label(muted_label("View"));
                combo(
                    ui,
                    "receive_view",
                    "",
                    &mut self.settings.receive_view,
                    &RECEIVE_VIEWS,
                    true,
                );
                if ui.button("Clear").clicked() {
                    self.monitor.clear();
                }
                ui.label(
                    RichText::new(format!("{} lines", self.monitor.len()))
                        .color(TEXT_DIM)
                        .size(11.0)
                        .monospace(),
                );
            });

            // 측정창 웰: 패널보다 깊은 인셋 안에 읽기 전용 스트림을 표시한다.
            egui::Frame::new()
                .fill(WELL_BACK)
                .corner_radius(egui::CornerRadius::same(6))
                .stroke(Stroke::new(1.0, Color32::from_rgb(30, 38, 48)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for line in &self.monitor {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&line.timestamp)
                                            .color(TEXT_DIM)
                                            .monospace()
                                            .size(12.5),
                                    );
                                    let dir_color = if line.direction.starts_with("RX") {
                                        RX_RED
                                    } else if line.direction.starts_with("TX") {
                                        ACCENT
                                    } else {
                                        TEXT_MUTED
                                    };
                                    ui.label(
                                        RichText::new(format!("[{}]", line.direction))
                                            .color(dir_color)
                                            .monospace()
                                            .size(12.5)
                                            .strong(),
                                    );
                                    if !line.body.is_empty() {
                                        ui.label(
                                            RichText::new(&line.body)
                                                .color(TEXT_MAIN)
                                                .monospace()
                                                .size(12.5),
                                        );
                                    }
                                });
                            }
                        });
                });
        });
    }

    fn send_section(&mut self, ui: &mut Ui) {
        section_frame().show(ui, |ui| {
            section_header(ui, "Manual Send", "Type ASCII or HEX payloads.");
            ui.horizontal(|ui| {
                ui.label(muted_label("Format"));
                combo(
                    ui,
                    "send_format",
                    "",
                    &mut self.settings.send_format,
                    &SEND_FORMATS,
                    true,
                );
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.send_text)
                        .desired_width(ui.available_width() - 90.0)
                        .font(egui::FontId::monospace(13.0)),
                );
                // Enter 키로 전송 (egui 관용 패턴: Enter로 포커스를 잃으면 전송)
                let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if response.lost_focus() && enter_pressed {
                    self.send_manual();
                    response.request_focus();
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Send").color(ACCENT_TEXT).strong())
                            .fill(ACCENT)
                            .min_size(egui::vec2(72.0, 28.0)),
                    )
                    .clicked()
                {
                    self.send_manual();
                }
            });
        });
    }

    fn shortcut_section(&mut self, ui: &mut Ui) {
        section_frame().show(ui, |ui| {
            section_header(ui, "Shortcut Buttons", "Right-click a slot to edit.");

            // 그룹 탭 (우클릭 시 이름 변경)
            ui.horizontal(|ui| {
                for group in 0..SHORTCUT_GROUP_COUNT {
                    let name = self
                        .settings
                        .shortcut_tab_names
                        .get(group)
                        .cloned()
                        .unwrap_or_else(|| format!("Group {}", group + 1));
                    let selected = self.selected_shortcut_tab == group;
                    let fill = if selected { ACCENT } else { FIELD_BACK };
                    let text_color = if selected { ACCENT_TEXT } else { TEXT_MAIN };
                    let response = ui.add(
                        egui::Button::new(RichText::new(name).color(text_color))
                            .fill(fill)
                            .min_size(egui::vec2(76.0, 24.0)),
                    );
                    if response.clicked() {
                        self.selected_shortcut_tab = group;
                    }
                    if response.secondary_clicked() {
                        self.selected_shortcut_tab = group;
                        self.rename_text = self
                            .settings
                            .shortcut_tab_names
                            .get(group)
                            .cloned()
                            .unwrap_or_default();
                        self.renaming_tab = Some(group);
                    }
                }
            });

            // 현재 그룹의 슬롯 10개를 5열 × 2행 프리셋 뱅크로 표시한다.
            let base = self.selected_shortcut_tab * SHORTCUTS_PER_GROUP;
            let width = (ui.available_width() - 32.0) / 5.0;
            for row in 0..2 {
                ui.horizontal(|ui| {
                    for col in 0..5 {
                        let index = base + row * 5 + col;
                        let Some(shortcut) = self.settings.shortcuts.get(index) else {
                            continue;
                        };
                        let has_data = !shortcut.data.trim().is_empty();
                        let name = if shortcut.name.trim().is_empty() {
                            format!("S{}", index + 1)
                        } else {
                            shortcut.name.clone()
                        };
                        let suffix = if has_data {
                            shortcut.format.clone()
                        } else {
                            "EMPTY".to_string()
                        };
                        let text_color = if has_data { TEXT_MAIN } else { TEXT_DIM };
                        let stroke_color = if has_data {
                            KEY_BORDER_ACTIVE
                        } else {
                            KEY_BORDER
                        };
                        let response = ui.add(
                            egui::Button::new(
                                RichText::new(format!("{name}    {suffix}"))
                                    .color(text_color)
                                    .strong()
                                    .size(12.5),
                            )
                            .fill(KEY_BACK)
                            .stroke(Stroke::new(1.0, stroke_color))
                            .min_size(egui::vec2(width, 34.0)),
                        );
                        if response.clicked() {
                            self.send_shortcut(index);
                        }
                        if response.secondary_clicked() {
                            self.begin_edit_shortcut(index);
                        }
                    }
                });
            }
        });
    }

    fn status_section(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let dot_color = if self.connection.is_some() {
                ACCENT
            } else {
                TEXT_DIM
            };
            ui.label(RichText::new("●").color(dot_color).size(10.0));
            ui.label(RichText::new(&self.status).color(TEXT_MUTED).size(12.0));

            // 우측: 로그 경로 + MCP 서버 토글/포트
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let running = self.mcp_task.is_some();
                    let mut mcp_checked = running;
                    if ui.checkbox(&mut mcp_checked, "MCP").changed() {
                        if mcp_checked {
                            match self.start_mcp_server() {
                                Ok(()) => {
                                    self.settings.mcp_enabled = true;
                                    self.save_settings();
                                    let port = self
                                        .mcp_running_port
                                        .unwrap_or(self.settings.mcp_port);
                                    self.set_status(&format!(
                                        "MCP 서버 시작: 127.0.0.1:{port}/mcp"
                                    ));
                                }
                                Err(e) => self.set_status(&e),
                            }
                        } else {
                            self.stop_mcp_server();
                            self.settings.mcp_enabled = false;
                            self.save_settings();
                            self.set_status("MCP 서버 중지");
                        }
                    }
                    ui.add_enabled(
                        !running,
                        egui::DragValue::new(&mut self.settings.mcp_port).range(1..=65535),
                    );
                    if running {
                        if let Some(port) = self.mcp_running_port {
                            ui.label(
                                RichText::new(format!("127.0.0.1:{port}/mcp"))
                                    .color(TEXT_DIM)
                                    .monospace()
                                    .size(11.0),
                            );
                        }
                    }
                    if self.log_enabled && !self.log_path.is_empty() {
                        ui.label(
                            RichText::new(&self.log_path)
                                .color(TEXT_DIM)
                                .monospace()
                                .size(11.0),
                        );
                    }
                    // 자동 업데이트 확인 토글/버튼
                    let mut update_enabled = self.settings.update_enabled;
                    if ui.checkbox(&mut update_enabled, "자동 업데이트").changed() {
                        self.settings.update_enabled = update_enabled;
                        self.save_settings();
                    }
                    if ui.button("업데이트 확인").clicked() {
                        self.start_update_check(true);
                    }
                },
            );
        });
    }

    // ---------- 다이얼로그 ----------

    fn show_dialogs(&mut self, ctx: &egui::Context) {
        // 단축 버튼 편집 창
        if self.editing_shortcut.is_some() {
            let mut open = true;
            let mut confirmed = false;
            let mut cancel_requested = false;
            let mut copy_requested = false;
            let title = {
                let state = self.editing_shortcut.as_ref().unwrap();
                format!("Edit Shortcut {}", state.index + 1)
            };
            let index = self.editing_shortcut.as_ref().unwrap().index;
            egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    let state = self.editing_shortcut.as_mut().unwrap();
                    ui.horizontal(|ui| {
                        ui.label(muted_label("Name"));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.name)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(muted_label("Format"));
                        combo(ui, "edit_format", "", &mut state.format, &SEND_FORMATS, true);
                    });
                    ui.label(muted_label("Data"));
                    ui.add(
                        egui::TextEdit::multiline(&mut state.data)
                            .desired_rows(6)
                            .desired_width(f32::INFINITY)
                            .font(egui::FontId::monospace(13.0)),
                    );
                    if !state.error.is_empty() {
                        ui.label(RichText::new(&state.error).color(RX_RED));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("COPY").clicked() {
                            copy_requested = true;
                        }
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Cancel").color(TEXT_MAIN),
                                        )
                                        .fill(FIELD_BACK),
                                    )
                                    .clicked()
                                {
                                    cancel_requested = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("OK").color(ACCENT_TEXT).strong(),
                                        )
                                        .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    confirmed = true;
                                }
                            },
                        );
                    });
                });

            if copy_requested {
                if let Some(state) = &self.editing_shortcut {
                    let data = state.data.clone();
                    let format = state.format.clone();
                    self.copy_shortcut_to_manual_send(&data, &format);
                }
            }

            if confirmed {
                let valid = match &self.editing_shortcut {
                    Some(state) => codec::parse(&state.data, &state.format),
                    None => Err("편집 상태가 없습니다.".to_string()),
                };
                match valid {
                    Ok(_) => {
                        let state = self.editing_shortcut.take().unwrap();
                        let name = if state.name.trim().is_empty() {
                            "Shortcut".to_string()
                        } else {
                            state.name.trim().to_string()
                        };
                        if let Some(slot) = self.settings.shortcuts.get_mut(index) {
                            slot.name = name;
                            slot.format = state.format;
                            slot.data = state.data;
                        }
                        self.save_settings();
                        open = false;
                    }
                    Err(e) => {
                        if let Some(state) = self.editing_shortcut.as_mut() {
                            state.error = e;
                        }
                        // 창은 열린 상태로 유지한다.
                        open = true;
                    }
                }
            }
            if cancel_requested || !open {
                self.editing_shortcut = None;
            }
        }

        // 그룹 탭 이름 변경 창
        if self.renaming_tab.is_some() {
            let mut open = true;
            let mut confirmed = false;
            let mut cancel_requested = false;
            egui::Window::new("Rename Shortcut Tab")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(muted_label("Tab Name"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rename_text)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Cancel").color(TEXT_MAIN),
                                        )
                                        .fill(FIELD_BACK),
                                    )
                                    .clicked()
                                {
                                    cancel_requested = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("OK").color(ACCENT_TEXT).strong(),
                                        )
                                        .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    confirmed = true;
                                }
                            },
                        );
                    });
                });

            if confirmed {
                if let Some(group) = self.renaming_tab {
                    let name = if self.rename_text.trim().is_empty() {
                        format!("Group {}", group + 1)
                    } else {
                        self.rename_text.trim().to_string()
                    };
                    if let Some(slot) = self.settings.shortcut_tab_names.get_mut(group) {
                        *slot = name;
                    }
                    self.save_settings();
                }
            }
            if cancel_requested || !open {
                self.renaming_tab = None;
            }
        }

        // 다이얼로그가 열려 있을 때 Escape는 취소로 처리한다.
        if self.editing_shortcut.is_some() || self.renaming_tab.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.editing_shortcut = None;
                self.renaming_tab = None;
            }
        }

        // 새 버전 안내 다이얼로그
        self.show_update_dialog(ctx);
        if self.pending_update.is_some()
            && !self.update_in_progress
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.pending_update = None;
            self.update_error = None;
        }
    }
}

impl eframe::App for SerialTermApp {
    /// UI가 숨겨져 있을 때도 호출되는 논리 단계 (이벤트/명령 폴링 전용)
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(30));
        self.poll_events();
        self.poll_commands();
        self.poll_updates();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Escape 키: 모니터 지우기 (다이얼로그가 없을 때만)
        let dialog_open = self.editing_shortcut.is_some()
            || self.renaming_tab.is_some()
            || self.pending_update.is_some();
        if !dialog_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.monitor.clear();
        }

        // 상단 패널
        egui::Panel::top("connection")
            .frame(
                egui::Frame::new()
                    .fill(APP_BACK)
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show(ui, |ui| {
                self.connection_section(ui);
            });

        // 하단 패널 스택: 상태(최하단) → 단축 버튼 → 수동 송신
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(APP_BACK)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                self.status_section(ui);
            });
        egui::Panel::bottom("shortcut")
            .frame(
                egui::Frame::new()
                    .fill(APP_BACK)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                self.shortcut_section(ui);
            });
        egui::Panel::bottom("send")
            .frame(
                egui::Frame::new()
                    .fill(APP_BACK)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                self.send_section(ui);
            });

        // 중앙 모니터
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(APP_BACK)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                self.monitor_section(ui);
            });

        self.show_dialogs(&ctx);
    }

    fn on_exit(&mut self) {
        self.stop_mcp_server();
        self.save_settings();
        self.close_transport_for_exit();
        self.close_log();
    }
}

/// 마지막 N줄의 시작 인덱스를 구한다 (count 없음/0이면 전체).
fn tail_start(len: usize, count: Option<usize>) -> usize {
    let take = match count {
        None => 100,
        Some(0) => len,
        Some(n) => n,
    };
    len - take.min(len)
}

/// 값이 주어졌을 때 허용 목록에 포함되는지 검증한다.
fn ensure_option_in(value: &Option<String>, options: &[&str], name: &str) -> Result<(), String> {
    match value {
        Some(v) if !options.contains(&v.as_str()) => {
            Err(format!("지원하지 않는 {name}: {v}"))
        }
        _ => Ok(()),
    }
}

/// 단축 버튼 하나를 JSON으로 변환한다.
fn shortcut_json(index: usize, shortcut: &settings::ShortcutSetting) -> Value {
    json!({
        "index": index,
        "group": index / SHORTCUTS_PER_GROUP,
        "name": shortcut.name,
        "format": shortcut.format,
        "data": shortcut.data,
    })
}

/// 목록에 없는 값이면 기본값으로 교체한다.
fn ensure_in_list(value: &mut String, options: &[&str], fallback: &str) {
    if !options.contains(&value.as_str()) {
        *value = fallback.to_string();
    }
}

fn muted_label(text: &str) -> RichText {
    RichText::new(text).color(TEXT_MUTED).size(12.0)
}

/// 섹션 패널 프레임 (채움 + 헤어라인 + 둥근 모서리 + 안쪽 여백)
fn section_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL_BACK)
        .corner_radius(egui::CornerRadius::same(8))
        .stroke(Stroke::new(1.0, PANEL_BORDER))
        .inner_margin(egui::Margin::same(12))
}

/// 섹션 제목 + 보조 설명 한 줄
fn section_header(ui: &mut Ui, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(13.0).strong().color(TEXT_MAIN));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(11.0).color(TEXT_MUTED));
        }
    });
    ui.add_space(4.0);
}

/// 문자열 콤보박스 (선택값은 `current`에 직접 바인딩)
fn combo(
    ui: &mut Ui,
    salt: &str,
    label: &str,
    current: &mut String,
    options: &[&str],
    enabled: bool,
) {
    if !label.is_empty() {
        ui.label(muted_label(label));
    }
    ui.scope(|ui| {
        if !enabled {
            ui.disable();
        }
        let _ = egui::ComboBox::from_id_salt(salt)
            .selected_text(current.clone())
            .show_ui(ui, |ui| {
                for option in options {
                    ui.selectable_value(current, option.to_string(), *option);
                }
            });
    });
}

/// TX/RX 인디케이터 (활성 시 색상 점등)
fn indicator(ui: &mut Ui, label: &str, active_color: Color32, active: bool) {
    let stroke = Stroke::new(
        1.0,
        if active {
            active_color
        } else {
            Color32::from_rgb(45, 56, 68)
        },
    );
    let dot_color = if active { active_color } else { TEXT_DIM };
    let text_color = if active { TEXT_MAIN } else { TEXT_MUTED };
    egui::Frame::new()
        .fill(IDLE_FILL)
        .stroke(stroke)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("●").color(dot_color).size(10.0));
                ui.label(RichText::new(label).color(text_color).strong().size(12.0));
            });
        });
}

/// 창 아이콘 (assets/icon.png 로드)
fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    // MCP 서버용 tokio 런타임 (앱 수명 동안 유지)
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio 런타임을 만들 수 없습니다.");
    let tokio_handle = runtime.handle().clone();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("reblessTerm")
        .with_inner_size([1280.0, 760.0])
        .with_min_inner_size([960.0, 620.0]);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "reblessTerm",
        options,
        Box::new(move |cc| Ok(Box::new(SerialTermApp::new(cc, tokio_handle)))),
    );
    drop(runtime);
    result
}

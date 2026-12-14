//! AI MCP 서버 (Streamable HTTP, rmcp)
//!
//! GUI 스레드가 소유한 앱 상태를 직접 건드리지 않고, 명령 채널로 GUI에 작업을 위임한다.
//! 모든 도구는 GUI 스레드에서 실행된 뒤 결과를 oneshot 채널로 돌려받는다.

use std::sync::{mpsc, Arc};
use std::time::Duration;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig,
};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::tower::{
    StreamableHttpServerConfig, StreamableHttpService,
};
use rmcp::{tool, tool_handler, tool_router, ErrorData, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// GUI 명령에 대한 응답 채널
pub type Reply = tokio::sync::oneshot::Sender<Result<Value, String>>;

/// GUI 스레드에 위임하는 앱 제어 명령
pub enum AppCommand {
    GetStatus {
        reply: Reply,
    },
    ListSerialPorts {
        reply: Reply,
    },
    SetSerialSettings {
        port: Option<String>,
        baud_rate: Option<String>,
        data_bits: Option<String>,
        parity: Option<String>,
        stop_bits: Option<String>,
        reply: Reply,
    },
    SetNetworkSettings {
        role: Option<String>,
        host: Option<String>,
        remote_port: Option<u16>,
        local_port: Option<u16>,
        reply: Reply,
    },
    SetMode {
        mode: String,
        reply: Reply,
    },
    Connect {
        reply: Reply,
    },
    Disconnect {
        reply: Reply,
    },
    Send {
        data: String,
        format: String,
        reply: Reply,
    },
    ReadMonitor {
        limit: Option<usize>,
        direction: Option<String>,
        reply: Reply,
    },
    ClearMonitor {
        reply: Reply,
    },
    SetViewSettings {
        send_format: Option<String>,
        receive_view: Option<String>,
        reply: Reply,
    },
    SetLogEnabled {
        enabled: bool,
        reply: Reply,
    },
    ReadLogFile {
        lines: Option<usize>,
        file: Option<String>,
        reply: Reply,
    },
    ListLogFiles {
        reply: Reply,
    },
    ListShortcuts {
        group: Option<usize>,
        reply: Reply,
    },
    SendShortcut {
        index: usize,
        reply: Reply,
    },
    SetShortcut {
        index: usize,
        name: Option<String>,
        format: Option<String>,
        data: Option<String>,
        reply: Reply,
    },
    RenameShortcutGroup {
        group: usize,
        name: String,
        reply: Reply,
    },
}

// ---------- 도구 파라미터 ----------

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetSerialSettingsParams {
    pub port: Option<String>,
    pub baud_rate: Option<String>,
    pub data_bits: Option<String>,
    pub parity: Option<String>,
    pub stop_bits: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetNetworkSettingsParams {
    /// TCP 역할: "Client" 또는 "Server" (TCP 탭으로 전환됨)
    pub role: Option<String>,
    pub host: Option<String>,
    pub remote_port: Option<u16>,
    pub local_port: Option<u16>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetModeParams {
    /// "Serial", "TCP", "TCP Client", "TCP Server", "UDP" 중 하나
    pub mode: String,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SendParams {
    pub data: String,
    /// "ASCII" (기본값) 또는 "HEX"
    pub format: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ReadMonitorParams {
    /// 최근 몇 줄을 가져올지 (기본값 100, 0이면 전체)
    pub limit: Option<usize>,
    /// "RX" 또는 "TX" 접두사로 필터링 (선택)
    pub direction: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetViewSettingsParams {
    pub send_format: Option<String>,
    pub receive_view: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetLogEnabledParams {
    pub enabled: bool,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ReadLogFileParams {
    /// 로그 파일 끝에서 몇 줄 읽을지 (기본값 100, 0이면 전체)
    pub lines: Option<usize>,
    /// 읽을 로그 파일 이름 (logs 폴더 기준, 생략 시 현재 세션 로그)
    pub file: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListShortcutsParams {
    /// 그룹 번호 0~9 (생략 시 전체 100개)
    pub group: Option<usize>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SendShortcutParams {
    /// 단축 버튼 번호 0~99
    pub index: usize,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SetShortcutParams {
    /// 단축 버튼 번호 0~99
    pub index: usize,
    pub name: Option<String>,
    pub format: Option<String>,
    pub data: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct RenameShortcutGroupParams {
    /// 그룹 번호 0~9
    pub group: usize,
    pub name: String,
}

// ---------- MCP 핸들러 ----------

#[derive(Clone)]
pub struct McpHandler {
    sender: mpsc::Sender<AppCommand>,
    ctx: egui::Context,
}

impl McpHandler {
    /// GUI 스레드에 명령을 보내고 응답을 기다린다.
    async fn call(
        &self,
        build: impl FnOnce(Reply) -> AppCommand,
    ) -> Result<Value, String> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel::<Result<Value, String>>();
        self.sender
            .send(build(reply_tx))
            .map_err(|_| "앱이 종료되어 명령을 전달할 수 없습니다.".to_string())?;
        // 창이 숨겨져 있어도 GUI가 명령을 처리하도록 깨운다.
        self.ctx.request_repaint();
        match tokio::time::timeout(Duration::from_secs(10), reply_rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("앱이 응답 없이 종료되었습니다.".to_string()),
            Err(_) => Err("앱 응답 시간 초과 (10초)".to_string()),
        }
    }
}

/// 명령 결과를 MCP 도구 결과로 변환한다 (실패는 isError 결과로 전달).
fn tool_result(result: Result<Value, String>) -> Result<CallToolResult, ErrorData> {
    match result {
        Ok(value) => Ok(CallToolResult::success(vec![ContentBlock::json(value)?])),
        Err(message) => Ok(CallToolResult::error(vec![ContentBlock::text(message)])),
    }
}

#[tool_router]
impl McpHandler {
    #[tool(description = "reblessTerm의 현재 연결 상태, 설정, 로그 정보를 반환합니다.")]
    async fn get_status(&self) -> Result<CallToolResult, ErrorData> {
        tool_result(self.call(|reply| AppCommand::GetStatus { reply }).await)
    }

    #[tool(description = "사용 가능한 시리얼 포트 목록을 새로고침하고 반환합니다.")]
    async fn list_serial_ports(&self) -> Result<CallToolResult, ErrorData> {
        tool_result(self.call(|reply| AppCommand::ListSerialPorts { reply }).await)
    }

    #[tool(description = "시리얼 설정을 변경합니다. 지정한 항목만 변경되며, 연결 중에는 사용할 수 없습니다.")]
    async fn set_serial_settings(
        &self,
        Parameters(params): Parameters<SetSerialSettingsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SetSerialSettings {
                port: params.port,
                baud_rate: params.baud_rate,
                data_bits: params.data_bits,
                parity: params.parity,
                stop_bits: params.stop_bits,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "TCP/UDP 네트워크 설정을 변경합니다. role을 지정하면 TCP 탭으로 전환됩니다. 연결 중에는 사용할 수 없습니다.")]
    async fn set_network_settings(
        &self,
        Parameters(params): Parameters<SetNetworkSettingsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SetNetworkSettings {
                role: params.role,
                host: params.host,
                remote_port: params.remote_port,
                local_port: params.local_port,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "연결 탭(모드)을 변경합니다. 허용 값: Serial, TCP, TCP Client, TCP Server, UDP. 연결 중에는 사용할 수 없습니다.")]
    async fn set_mode(
        &self,
        Parameters(params): Parameters<SetModeParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SetMode {
                mode: params.mode,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "현재 탭/설정으로 연결합니다. 이미 연결되어 있으면 오류를 반환합니다.")]
    async fn connect(&self) -> Result<CallToolResult, ErrorData> {
        tool_result(self.call(|reply| AppCommand::Connect { reply }).await)
    }

    #[tool(description = "현재 연결을 해제합니다.")]
    async fn disconnect(&self) -> Result<CallToolResult, ErrorData> {
        tool_result(self.call(|reply| AppCommand::Disconnect { reply }).await)
    }

    #[tool(description = "데이터를 전송합니다. format은 ASCII 또는 HEX입니다. HEX는 '01 02', '01-02', '0x01,0x02', '0102' 형식을 지원합니다.")]
    async fn send(
        &self,
        Parameters(params): Parameters<SendParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let format = params
            .format
            .unwrap_or_else(|| "ASCII".to_string());
        tool_result(
            self.call(|reply| AppCommand::Send {
                data: params.data,
                format,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "모니터(RX/TX 화면)에 표시된 최근 줄을 반환합니다. limit은 최근 N줄(기본 100, 0이면 전체), direction으로 RX/TX 필터링이 가능합니다.")]
    async fn read_monitor(
        &self,
        Parameters(params): Parameters<ReadMonitorParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::ReadMonitor {
                limit: params.limit,
                direction: params.direction,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "모니터 화면을 지웁니다.")]
    async fn clear_monitor(&self) -> Result<CallToolResult, ErrorData> {
        tool_result(self.call(|reply| AppCommand::ClearMonitor { reply }).await)
    }

    #[tool(description = "송신 형식(ASCII/HEX)과 수신 표시 방식(ASCII, HEX, ASCII + HEX)을 변경합니다.")]
    async fn set_view_settings(
        &self,
        Parameters(params): Parameters<SetViewSettingsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SetViewSettings {
                send_format: params.send_format,
                receive_view: params.receive_view,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "로그 파일 기록을 켜거나 끕니다. 켜면 실행 폴더의 logs/에 날짜별 로그 파일이 생성됩니다.")]
    async fn set_log_enabled(
        &self,
        Parameters(params): Parameters<SetLogEnabledParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SetLogEnabled {
                enabled: params.enabled,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "로그 파일의 끝부분을 읽어 반환합니다. file을 지정하면 logs 폴더의 해당 파일을, 생략하면 현재 세션 로그를 읽습니다.")]
    async fn read_log_file(
        &self,
        Parameters(params): Parameters<ReadLogFileParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::ReadLogFile {
                lines: params.lines,
                file: params.file,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "logs 폴더에 있는 로그 파일 목록(이름, 크기, 수정 시각)을 반환합니다.")]
    async fn list_log_files(&self) -> Result<CallToolResult, ErrorData> {
        tool_result(self.call(|reply| AppCommand::ListLogFiles { reply }).await)
    }

    #[tool(description = "단축 버튼 목록을 반환합니다. group(0~9)을 생략하면 전체 100개를 반환합니다.")]
    async fn list_shortcuts(
        &self,
        Parameters(params): Parameters<ListShortcutsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::ListShortcuts {
                group: params.group,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "단축 버튼(index 0~99)을 전송합니다. 데이터가 비어 있으면 오류를 반환합니다.")]
    async fn send_shortcut(
        &self,
        Parameters(params): Parameters<SendShortcutParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SendShortcut {
                index: params.index,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "단축 버튼(index 0~99)의 이름/형식/데이터를 변경하고 저장합니다.")]
    async fn set_shortcut(
        &self,
        Parameters(params): Parameters<SetShortcutParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::SetShortcut {
                index: params.index,
                name: params.name,
                format: params.format,
                data: params.data,
                reply,
            })
            .await,
        )
    }

    #[tool(description = "단축 버튼 그룹 탭(group 0~9)의 이름을 변경하고 저장합니다.")]
    async fn rename_shortcut_group(
        &self,
        Parameters(params): Parameters<RenameShortcutGroupParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_result(
            self.call(|reply| AppCommand::RenameShortcutGroup {
                group: params.group,
                name: params.name,
                reply,
            })
            .await,
        )
    }
}

#[tool_handler]
impl ServerHandler for McpHandler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "reblessTerm",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "Serial/TCP/UDP 통신 테스트 앱을 제어합니다. get_status로 상태를 확인하고, \
                 필요하면 set_serial_settings/set_network_settings/set_mode로 설정한 뒤 connect로 연결하세요. \
                 send로 전송하고, read_monitor/read_log_file로 수신 내용을 확인합니다.",
            )
    }
}

/// MCP HTTP 서버를 실행한다 (127.0.0.1:{port}/mcp). 종료 시 AbortHandle로 중단된다.
pub async fn serve(
    listener: std::net::TcpListener,
    sender: mpsc::Sender<AppCommand>,
    wake_ctx: egui::Context,
) {
    let factory_sender = sender.clone();
    let factory_ctx = wake_ctx.clone();
    let service = StreamableHttpService::new(
        move || -> Result<McpHandler, std::io::Error> {
            Ok(McpHandler {
                sender: factory_sender.clone(),
                ctx: factory_ctx.clone(),
            })
        },
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default(),
    );

    let app = axum::Router::new()
        .route("/mcp", axum::routing::any(mcp_http_handler))
        .with_state(service);

    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    let _ = axum::serve(listener, app).await;
}

async fn mcp_http_handler(
    axum::extract::State(service): axum::extract::State<
        StreamableHttpService<McpHandler, LocalSessionManager>,
    >,
    request: axum::extract::Request,
) -> axum::response::Response {
    let response = service.handle(request).await;
    let (parts, body) = response.into_parts();
    axum::response::Response::from_parts(parts, axum::body::Body::new(body))
}

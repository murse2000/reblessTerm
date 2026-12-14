# reblessTerm

Rust(egui) 기반 시리얼, TCP, UDP 통신 테스트 프로그램입니다. AI가 제어할 수 있는 MCP 서버를 함께 제공합니다.

기존 C# WinForms 버전은 `legacy/` 폴더에 보관되어 있습니다.

## 주요 기능

- Serial, TCP Client, TCP Server, UDP 통신
- ASCII 또는 HEX 송신
- ASCII/HEX 수신 표시 (모니터)
- 타임스탬프 포함 로그 파일 저장
- 사용자가 등록 가능한 단축 송신 버튼 100개 (10그룹 × 10슬롯)
- 단축 버튼/그룹 이름/연결 설정 자동 저장
- 참고: 시리얼 패리티는 None/Odd/Even, 스톱 비트는 1/2만 지원합니다 (`serialport` 크레이트 제한)

## 빌드 및 실행

```powershell
# 개발 빌드
cargo build

# 릴리스 빌드 (또는 .\build.ps1)
cargo build --release
```

실행 파일은 `target\release\reblessTerm.exe` 입니다.

설정은 OS별 사용자 설정 폴더에 저장됩니다 (예: Windows `%APPDATA%\reblessTerm\settings.toml`).

## MCP 서버 (AI 제어)

앱 시작 시 MCP 서버가 기본으로 켜져 있습니다. 기본 주소는 `http://127.0.0.1:8765/mcp` 이며, 하단 상태바의 **MCP** 체크박스로 끌 수 있고 포트는 서버가 꺼져 있을 때 변경할 수 있습니다. 포트 충돌 등으로 시작에 실패하면 상태 메시지에 표시됩니다.

Claude Code에서 연결하는 예시:

```bash
claude mcp add --transport http reblessTerm http://127.0.0.1:8765/mcp
```

제공 도구:

| 도구 | 설명 |
|---|---|
| `get_status` | 연결 상태, 설정, 로그 경로, MCP 상태 조회 |
| `list_serial_ports` | 시리얼 포트 목록 새로고침/조회 |
| `set_serial_settings` | 포트/속도/데이터비트/패리티/스톱비트 변경 |
| `set_network_settings` | TCP 역할/호스트/포트 변경 |
| `set_mode` | 연결 탭 변경 (Serial/TCP/UDP) |
| `connect` / `disconnect` | 현재 설정으로 연결/해제 |
| `send` | ASCII/HEX 데이터 전송 |
| `read_monitor` | 화면에 표시된 RX/TX 줄 조회 |
| `clear_monitor` | 모니터 화면 지우기 |
| `set_view_settings` | 송신 형식/수신 표시 방식 변경 |
| `set_log_enabled` | 로그 파일 기록 켜기/끄기 |
| `read_log_file` | 로그 파일 끝부분 읽기 (파일 지정 가능) |
| `list_log_files` | logs 폴더의 로그 파일 목록 조회 |
| `list_shortcuts` | 단축 버튼 목록 조회 |
| `send_shortcut` | 단축 버튼 전송 |
| `set_shortcut` | 단축 버튼 이름/형식/데이터 변경 |
| `rename_shortcut_group` | 단축 버튼 그룹 이름 변경 |

## HEX 입력 형식

아래 형식을 모두 지원합니다.

```text
01 02 0D 0A
01-02-0D-0A
0x01, 0x02, 0x0D, 0x0A
01020D0A
```

## 로그

로그 사용을 체크하면 실행 폴더의 `logs` 디렉터리에 날짜별 로그 파일(`yyyyMMdd_HHmmss.log`)이 생성됩니다.

## 테스트

```powershell
cargo test
```

HEX 변환 단위 테스트와 TCP 서버 송수신/종료 테스트를 포함합니다.

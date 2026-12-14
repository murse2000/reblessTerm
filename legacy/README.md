# reblessTerm

C# WinForms 기반 시리얼, TCP, UDP 통신 테스트 프로그램입니다.

## 주요 기능

- Serial, TCP Client, TCP Server, UDP 통신
- ASCII 또는 HEX 송신
- ASCII/HEX 수신 표시
- 타임스탬프 포함 로그 파일 저장
- 사용자가 등록 가능한 단축 송신 버튼 20개
- 단축 버튼 설정 자동 저장

## 빌드

Visual Studio에서 `reblessTerm.csproj`를 열고 빌드하세요.

대상 프레임워크는 `.NET Framework 4.8`입니다.

## HEX 입력 형식

아래 형식을 모두 지원합니다.

```text
01 02 0D 0A
01-02-0D-0A
0x01, 0x02, 0x0D, 0x0A
01020D0A
```

## 로그

로그 사용을 체크하면 실행 폴더의 `logs` 디렉터리에 날짜별 로그 파일이 생성됩니다.

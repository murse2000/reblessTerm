fn main() {
    // Windows 실행 파일 아이콘 임베드 (작업 표시줄 기본 회색 아이콘 방지)
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/reblessTerm.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=아이콘 리소스 임베드 실패: {e:?}");
        }
    }
    println!("cargo:rerun-if-changed=assets/reblessTerm.ico");
}

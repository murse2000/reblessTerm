//! Serial/TCP/UDP 전송 계층 (기존 C# ITransport 구현부 이식)
//!
//! 수신은 전용 스레드에서 수행하고 `TransportEvent` 채널로 GUI에 전달한다.
//! 시리얼 송신은 송신 큐에 넣고 즉시 성공 처리하며, 전용 스레드가 실제 포트 쓰기를 맡는다.
//! TCP/UDP 송신은 연결 핸들을 GUI 스레드가 직접 사용한다.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use serialport::SerialPort;

/// 전송 계층에서 GUI로 전달하는 이벤트
pub enum TransportEvent {
    /// 수신 데이터
    Data(Vec<u8>),
    /// 상태 메시지 (연결됨, 끊김 등)
    Status(String),
}

/// 사용 가능한 시리얼 포트 이름 목록 (정렬됨)
pub fn available_serial_ports() -> Vec<String> {
    match serialport::available_ports() {
        Ok(ports) => {
            let mut names: Vec<String> = ports.iter().map(|p| p.port_name.clone()).collect();
            names.sort();
            names
        }
        Err(_) => Vec::new(),
    }
}

/// TCP 서버 공유 상태 (송신 스트림 + 현재 클라이언트 중지 플래그)
struct ServerShared {
    writer: Option<TcpStream>,
    client_stop: Option<Arc<AtomicBool>>,
}

enum Writer {
    /// 시리얼: 송신 큐 (전용 스레드가 실제 포트 쓰기를 수행)
    Serial(mpsc::Sender<Vec<u8>>),
    Tcp(TcpStream),
    /// TCP 서버: 수락된 클라이언트 스트림과 중지 플래그를 공유한다.
    TcpServer(Arc<Mutex<ServerShared>>),
    Udp(Arc<UdpSocket>, Arc<Mutex<SocketAddr>>),
}

/// 열린 연결 핸들
pub struct Connection {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// 시리얼 송신 스레드 (TCP/UDP는 없음)
    writer_thread: Option<std::thread::JoinHandle<()>>,
    writer: Writer,
}

impl Connection {
    /// 데이터를 전송한다.
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        match &mut self.writer {
            Writer::Serial(queue) => {
                // 수신 측 상태와 무관하게 송신은 큐에 넣고 즉시 성공 처리한다.
                // 실제 포트 쓰기는 송신 스레드가 맡는다.
                queue
                    .send(bytes.to_vec())
                    .map_err(|_| "시리얼 송신 스레드가 종료되었습니다.".to_string())?;
                Ok(())
            }
            Writer::Tcp(stream) => {
                stream.write_all(bytes).map_err(|e| e.to_string())?;
                stream.flush().map_err(|e| e.to_string())?;
                Ok(())
            }
            Writer::TcpServer(shared) => {
                let mut guard = shared.lock().map_err(|e| e.to_string())?;
                match guard.writer.as_mut() {
                    Some(stream) => {
                        stream.write_all(bytes).map_err(|e| e.to_string())?;
                        stream.flush().map_err(|e| e.to_string())?;
                        Ok(())
                    }
                    None => Err("No TCP client is connected.".to_string()),
                }
            }
            Writer::Udp(socket, remote) => {
                let addr = *remote.lock().map_err(|e| e.to_string())?;
                socket
                    .send_to(bytes, addr)
                    .map_err(|e| e.to_string())?;
                Ok(())
            }
        }
    }

    /// 연결을 종료하고 수신 스레드를 정리한다.
    pub fn close(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // TCP 스트림을 shutdown하면 블로킹 중인 읽기 루프가 종료된다.
        let shutdown_result = match &self.writer {
            Writer::Tcp(stream) => stream.shutdown(Shutdown::Both),
            Writer::TcpServer(shared) => {
                // 락을 join 전에 명시적으로 해제한다.
                if let Ok(guard) = shared.lock() {
                    if let Some(stop) = &guard.client_stop {
                        stop.store(true, Ordering::SeqCst);
                    }
                    if let Some(stream) = guard.writer.as_ref() {
                        let _ = stream.shutdown(Shutdown::Both);
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        };
        let _ = shutdown_result;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Some(thread) = self.writer_thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

/// 시리얼 포트를 연다.
pub fn open_serial(
    port_name: &str,
    baud_rate: u32,
    data_bits: u8,
    parity: &str,
    stop_bits: &str,
    tx: mpsc::Sender<TransportEvent>,
) -> Result<Connection, String> {
    // serialport 크레이트는 Mark/Space 패리티와 1.5 스톱 비트를 지원하지 않으므로 거부한다.
    let parity_value = match parity {
        "None" => serialport::Parity::None,
        "Odd" => serialport::Parity::Odd,
        "Even" => serialport::Parity::Even,
        other => {
            return Err(format!("지원하지 않는 패리티: {other} (None/Odd/Even)"));
        }
    };
    let stop_value = match stop_bits {
        "1" => serialport::StopBits::One,
        "2" => serialport::StopBits::Two,
        other => {
            return Err(format!("지원하지 않는 스톱 비트: {other} (1/2)"));
        }
    };
    let data_bits_value = match data_bits {
        5 => serialport::DataBits::Five,
        6 => serialport::DataBits::Six,
        7 => serialport::DataBits::Seven,
        _ => serialport::DataBits::Eight,
    };

    let builder = serialport::new(port_name, baud_rate)
        .data_bits(data_bits_value)
        .parity(parity_value)
        .stop_bits(stop_value)
        // 비Windows에서는 읽기/쓰기 공통 타임아웃으로 사용한다 (레거시 500ms).
        .timeout(Duration::from_millis(500));
    let port = builder
        .open_native()
        .map_err(|e| format!("시리얼 포트 열기 실패 ({port_name}): {e}"))?;
    apply_platform_timeouts(&port)?;

    let mut rx_port = port
        .try_clone()
        .map_err(|e| format!("시리얼 수신 핸들 복제 실패: {e}"))?;

    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_tx = tx.clone();
    let thread = std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while !thread_stop.load(Ordering::SeqCst) {
            match rx_port.read(&mut buffer) {
                Ok(n) if n > 0 => {
                    let _ = thread_tx.send(TransportEvent::Data(buffer[..n].to_vec()));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    let _ = thread_tx.send(TransportEvent::Status(format!(
                        "Serial read stopped: {e}"
                    )));
                    break;
                }
            }
        }
    });

    // 송신 스레드: 큐에 쌓인 데이터를 포트로 내보낸다.
    // 쓰기가 실패(타임아웃 등)하면 잠시 후 재시도하며, 수신 측이 받을 수 있게 되면 전달된다.
    let (write_tx, write_rx) = mpsc::channel::<Vec<u8>>();
    let writer_stop = stop.clone();
    let writer_thread = std::thread::spawn(move || {
        let mut tx_port = port;
        while !writer_stop.load(Ordering::SeqCst) {
            let data = match write_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(data) => data,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            let mut offset = 0;
            while offset < data.len() && !writer_stop.load(Ordering::SeqCst) {
                match tx_port.write(&data[offset..]) {
                    Ok(0) => std::thread::sleep(Duration::from_millis(5)),
                    Ok(n) => offset += n,
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        }
    });

    let _ = tx.send(TransportEvent::Status(format!(
        "Serial opened: {port_name}"
    )));

    Ok(Connection {
        stop,
        thread: Some(thread),
        writer_thread: Some(writer_thread),
        writer: Writer::Serial(write_tx),
    })
}

/// Windows는 같은 파일 객체의 동기 읽기/쓰기를 직렬화하므로, 읽기 타임아웃을 짧게 두어
/// 대기 중인 ReadFile이 송신(WriteFile)을 막지 않게 한다. 쓰기 타임아웃은 500ms 유지.
#[cfg(windows)]
fn apply_platform_timeouts(port: &serialport::COMPort) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct CommTimeouts {
        read_interval_timeout: u32,
        read_total_timeout_multiplier: u32,
        read_total_timeout_constant: u32,
        write_total_timeout_multiplier: u32,
        write_total_timeout_constant: u32,
    }
    unsafe extern "system" {
        fn SetCommTimeouts(handle: *mut core::ffi::c_void, timeouts: *const CommTimeouts) -> i32;
    }

    let timeouts = CommTimeouts {
        read_interval_timeout: u32::MAX,
        read_total_timeout_multiplier: u32::MAX,
        read_total_timeout_constant: 2,
        write_total_timeout_multiplier: 0,
        write_total_timeout_constant: 500,
    };
    let ok = unsafe { SetCommTimeouts(port.as_raw_handle(), &timeouts) };
    if ok == 0 {
        return Err(format!(
            "시리얼 타임아웃 설정 실패: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

/// 비Windows는 읽기/쓰기가 서로를 막지 않으므로 공통 타임아웃(500ms)을 그대로 쓴다.
#[cfg(not(windows))]
fn apply_platform_timeouts(_port: &impl serialport::SerialPort) -> Result<(), String> {
    Ok(())
}

/// TCP 클라이언트로 접속한다.
pub fn open_tcp_client(
    host: &str,
    port: u16,
    tx: mpsc::Sender<TransportEvent>,
) -> Result<Connection, String> {
    let stream = TcpStream::connect((host, port))
        .map_err(|e| format!("TCP 접속 실패 ({host}:{port}): {e}"))?;
    let mut rx_stream = stream
        .try_clone()
        .map_err(|e| format!("TCP 수신 핸들 복제 실패: {e}"))?;
    // 종료 플래그를 주기적으로 확인하도록 읽기에 타임아웃을 건다.
    let _ = rx_stream.set_read_timeout(Some(Duration::from_millis(200)));

    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_tx = tx.clone();
    let thread = std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        while !thread_stop.load(Ordering::SeqCst) {
            match rx_stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    let _ = thread_tx.send(TransportEvent::Data(buffer[..n].to_vec()));
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => {
                    if !thread_stop.load(Ordering::SeqCst) {
                        let _ = thread_tx.send(TransportEvent::Status(format!(
                            "TCP receive stopped: {e}"
                        )));
                    }
                    break;
                }
            }
        }
    });

    let _ = tx.send(TransportEvent::Status(format!(
        "TCP client connected: {host}:{port}"
    )));

    Ok(Connection {
        stop,
        thread: Some(thread),
        writer_thread: None,
        writer: Writer::Tcp(stream),
    })
}

/// TCP 서버를 연다. 새 클라이언트가 접속하면 기존 클라이언트를 교체한다.
pub fn open_tcp_server(
    local_port: u16,
    tx: mpsc::Sender<TransportEvent>,
) -> Result<Connection, String> {
    let listener = TcpListener::bind(("0.0.0.0", local_port))
        .map_err(|e| format!("TCP 서버 열기 실패 (포트 {local_port}): {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("TCP 서버 설정 실패: {e}"))?;

    let shared = Arc::new(Mutex::new(ServerShared {
        writer: None,
        client_stop: None,
    }));
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_shared = shared.clone();
    let thread_tx = tx.clone();
    let thread = std::thread::spawn(move || {
        while !thread_stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, addr)) => {
                    // 논블로킹 리스너에서 수락된 소켓은 블로킹 모드로 되돌린다.
                    let _ = stream.set_nonblocking(false);
                    // 종료 플래그를 주기적으로 확인하도록 읽기에 타임아웃을 건다.
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));

                    // 기존 클라이언트가 있으면 교체한다 (레거시 의도대로 동작).
                    let client_stop = Arc::new(AtomicBool::new(false));
                    {
                        let mut guard = match thread_shared.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        if let Some(old_stop) = guard.client_stop.take() {
                            old_stop.store(true, Ordering::SeqCst);
                        }
                        if let Some(old) = guard.writer.take() {
                            let _ = old.shutdown(Shutdown::Both);
                        }
                        match stream.try_clone() {
                            Ok(clone) => guard.writer = Some(clone),
                            Err(_) => guard.writer = None,
                        }
                        guard.client_stop = Some(client_stop.clone());
                    }
                    let _ = thread_tx.send(TransportEvent::Status(format!(
                        "TCP client accepted: {addr}"
                    )));

                    // 읽기 루프는 클라이언트별 스레드에서 수행한다 (새 클라이언트 수락 가능).
                    let reader_stop = client_stop;
                    let reader_global_stop = thread_stop.clone();
                    let reader_shared = thread_shared.clone();
                    let reader_tx = thread_tx.clone();
                    std::thread::spawn(move || {
                        let mut buffer = [0u8; 8192];
                        while !reader_stop.load(Ordering::SeqCst)
                            && !reader_global_stop.load(Ordering::SeqCst)
                        {
                            match stream.read(&mut buffer) {
                                Ok(0) => break,
                                Ok(n) => {
                                    let _ = reader_tx
                                        .send(TransportEvent::Data(buffer[..n].to_vec()));
                                }
                                Err(e)
                                    if matches!(
                                        e.kind(),
                                        std::io::ErrorKind::WouldBlock
                                            | std::io::ErrorKind::TimedOut
                                    ) => {}
                                Err(e) => {
                                    if !reader_stop.load(Ordering::SeqCst)
                                        && !reader_global_stop.load(Ordering::SeqCst)
                                    {
                                        let _ = reader_tx.send(TransportEvent::Status(
                                            format!("TCP client disconnected: {e}"),
                                        ));
                                    }
                                    break;
                                }
                            }
                        }
                        // 현재 클라이언트일 때만 공유 상태를 정리한다.
                        if let Ok(mut guard) = reader_shared.lock() {
                            let is_current = guard
                                .client_stop
                                .as_ref()
                                .map(|s| Arc::ptr_eq(s, &reader_stop))
                                .unwrap_or(false);
                            if is_current {
                                guard.writer = None;
                                guard.client_stop = None;
                            }
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => {
                    if !thread_stop.load(Ordering::SeqCst) {
                        let _ = thread_tx.send(TransportEvent::Status(format!(
                            "TCP accept stopped: {e}"
                        )));
                    }
                    break;
                }
            }
        }
        // 서버 종료 시 현재 클라이언트 읽기도 중단한다.
        if let Ok(mut guard) = thread_shared.lock() {
            if let Some(s) = guard.client_stop.take() {
                s.store(true, Ordering::SeqCst);
            }
            if let Some(stream) = guard.writer.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    });

    let _ = tx.send(TransportEvent::Status(format!(
        "TCP server listening: {local_port}"
    )));

    Ok(Connection {
        stop,
        thread: Some(thread),
        writer_thread: None,
        writer: Writer::TcpServer(shared),
    })
}

/// UDP 소켓을 열고 원격 주소로 송신한다. 수신 시 원격 주소를 발신자로 갱신한다.
pub fn open_udp(
    local_port: u16,
    host: &str,
    port: u16,
    tx: mpsc::Sender<TransportEvent>,
) -> Result<Connection, String> {
    let socket = UdpSocket::bind(("0.0.0.0", local_port))
        .map_err(|e| format!("UDP 열기 실패 (로컬 포트 {local_port}): {e}"))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .map_err(|e| format!("UDP 설정 실패: {e}"))?;

    let mut addrs_iter = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("UDP 원격 주소 해석 실패 ({host}:{port}): {e}"))?;
    let first = addrs_iter.next();
    // C# 구현과 동일하게 IPv4 주소를 우선 선택한다.
    let remote_addr = addrs_iter
        .find(|a| a.is_ipv4())
        .or(first)
        .ok_or_else(|| format!("UDP 원격 주소 해석 결과가 없습니다: {host}:{port}"))?;

    let socket = Arc::new(socket);
    let remote = Arc::new(Mutex::new(remote_addr));

    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_socket = socket.clone();
    let thread_remote = remote.clone();
    let thread_tx = tx.clone();
    let thread = std::thread::spawn(move || {
        let mut buffer = vec![0u8; 65535];
        while !thread_stop.load(Ordering::SeqCst) {
            match thread_socket.recv_from(&mut buffer) {
                Ok((n, sender)) => {
                    if let Ok(mut guard) = thread_remote.lock() {
                        *guard = sender;
                    }
                    let _ = thread_tx.send(TransportEvent::Data(buffer[..n].to_vec()));
                    let _ = thread_tx.send(TransportEvent::Status(format!(
                        "UDP received from: {sender}"
                    )));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    if !thread_stop.load(Ordering::SeqCst) {
                        let _ = thread_tx.send(TransportEvent::Status(format!(
                            "UDP receive stopped: {e}"
                        )));
                    }
                }
            }
        }
    });

    let _ = tx.send(TransportEvent::Status(format!(
        "UDP opened: local {local_port}, remote {remote_addr}"
    )));

    Ok(Connection {
        stop,
        thread: Some(thread),
        writer_thread: None,
        writer: Writer::Udp(socket, remote),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn tcp_server_send_and_close() {
        // 빈 포트를 확보한다.
        let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let (tx, rx) = mpsc::channel();
        let mut conn = open_tcp_server(port, tx).unwrap();

        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.write_all(b"PING").unwrap();

        // 서버가 PING을 수신할 때까지 이벤트를 기다린다.
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got_ping = false;
        while Instant::now() < deadline && !got_ping {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(TransportEvent::Data(bytes)) if bytes == b"PING" => got_ping = true,
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(got_ping, "서버가 PING을 받지 못했습니다");

        conn.send(b"HELLO").unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut buf = [0u8; 16];
        let n = client.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"HELLO");

        // close가 블로킹 읽기 루프를 해제하고 스레드를 정리해야 한다.
        conn.close();
    }

    #[test]
    fn tcp_server_replaces_connected_client() {
        let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let (tx, _rx) = mpsc::channel();
        let mut conn = open_tcp_server(port, tx).unwrap();

        let mut client1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client1
            .set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        // 첫 클라이언트가 수락될 때까지 잠시 대기한다.
        std::thread::sleep(Duration::from_millis(300));

        let mut client2 = TcpStream::connect(("127.0.0.1", port)).unwrap();

        // 교체가 일어나 첫 클라이언트 연결이 닫힐 때까지 기다린다.
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut closed = false;
        let mut buf = [0u8; 16];
        while Instant::now() < deadline && !closed {
            match client1.read(&mut buf) {
                Ok(0) => closed = true,
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => closed = true,
            }
        }
        assert!(closed, "새 클라이언트 접속 시 기존 클라이언트가 교체되지 않았습니다");

        // 이후 전송은 두 번째 클라이언트로 향한다.
        conn.send(b"HELLO2").unwrap();
        client2
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let n = client2.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"HELLO2");

        conn.close();
    }
}

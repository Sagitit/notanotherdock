//! HTTPS requests through WinHTTP.

use std::io::Write;
use std::time::Instant;
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

struct Handle(*mut core::ffi::c_void);

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) enum Phase { Open, Connect, Send, Receive, Read }

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) enum Failure { Address, Http, TooLarge, Write, Windows(Phase, u32) }

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Address => f.write_str("bad-address"),
            Self::Http => f.write_str("http-error"),
            Self::TooLarge => f.write_str("too-large"),
            Self::Write => f.write_str("write-error"),
            Self::Windows(phase, code) => {
                let phase = match phase {
                    Phase::Open => "open", Phase::Connect => "connect", Phase::Send => "send",
                    Phase::Receive => "receive", Phase::Read => "read",
                };
                let kind = if code == 0x80072EE2 { "timeout" } else { "windows-error" };
                write!(f, "{phase}-{kind} code=0x{code:08X}")
            }
        }
    }
}

#[derive(Default)]
struct Trace { status: Option<u16>, failure: Option<Failure> }

impl Trace {
    fn windows(&mut self, phase: Phase, error: windows::core::Error) -> String {
        self.failure = Some(Failure::Windows(phase, error.code().0 as u32));
        if matches!(phase, Phase::Read) { crate::lang::t("the download broke off") } else { crate::lang::t("no connection") }.into()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Downloads `url` (HTTPS; plain HTTP only from this PC, in test builds), at most `max` bytes.
pub fn get(url: &str, max: usize, accept: &str) -> std::result::Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    get_into(url, max, accept, &mut bytes)?;
    Ok(bytes)
}

pub fn get_into(url: &str, max: usize, accept: &str, out: impl Write) -> std::result::Result<(), String> {
    request(url, max, accept, "", None, out, &mut Trace::default())
}

pub fn get_tracked(url: &str, max: usize, accept: &str, activity: Option<&crate::diagnostics::Activity>, step: crate::diagnostics::NetworkStep) -> std::result::Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    get_into_tracked(url, max, accept, &mut bytes, activity, step)?;
    Ok(bytes)
}

pub fn get_into_tracked(url: &str, max: usize, accept: &str, out: impl Write, activity: Option<&crate::diagnostics::Activity>, step: crate::diagnostics::NetworkStep) -> std::result::Result<(), String> {
    if activity.is_none() {
        return get_into(url, max, accept, out);
    }
    let mut trace = Trace::default();
    let started = Instant::now();
    let result = request(url, max, accept, "", None, out, &mut trace);
    crate::diagnostics::record_network(activity, step, started.elapsed(), trace.status, trace.failure);
    result
}

pub fn post_support_log(url: &str, report: &str) -> std::result::Result<(), String> {
    if report.len() > 24 * 1024 {
        return Err(crate::lang::t("support log is too big").into());
    }
    request(url, 0, "", "", Some(report.as_bytes()), std::io::sink(), &mut Trace::default())
}

/// A GET that carries extra request headers (each line ending in "\r\n"), such as a sign-in.
/// It never follows a redirect, so the headers reach only `url`'s server. On failure, the
/// HTTP status if the server answered.
pub fn get_signed(url: &str, max: usize, accept: &str, headers: &str) -> std::result::Result<Vec<u8>, Option<u16>> {
    let mut bytes = Vec::new();
    let mut trace = Trace::default();
    match request(url, max, accept, headers, None, &mut bytes, &mut trace) {
        Ok(()) => Ok(bytes),
        Err(_) => Err(trace.status),
    }
}

fn request(url: &str, max: usize, accept: &str, extra: &str, body: Option<&[u8]>, mut out: impl Write, trace: &mut Trace) -> std::result::Result<(), String> {
    let wurl: Vec<u16> = url.encode_utf16().collect();
    let mut host = vec![0u16; 256];
    let mut path = vec![0u16; 2048];
    let mut uc = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: PWSTR(host.as_mut_ptr()),
        dwHostNameLength: host.len() as u32,
        lpszUrlPath: PWSTR(path.as_mut_ptr()),
        dwUrlPathLength: path.len() as u32,
        ..Default::default()
    };
    unsafe {
        WinHttpCrackUrl(&wurl, 0, &mut uc).map_err(|_| { trace.failure = Some(Failure::Address); "bad address".to_string() })?;
        let host_s = String::from_utf16_lossy(&host[..uc.dwHostNameLength as usize]);
        let secure = uc.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let loopback = matches!(host_s.as_str(), "localhost" | "127.0.0.1");
        let local = loopback && if body.is_some() { cfg!(test) } else { cfg!(feature = "update-test") };
        if !secure && !local {
            trace.failure = Some(Failure::Address);
            return Err("not a secure address".into());
        }
        let session = Handle(WinHttpOpen(w!("HarborDock"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(trace.windows(Phase::Open, windows::core::Error::from_win32()));
        }
        if body.is_some() {
            WinHttpSetTimeouts(session.0, 5_000, 5_000, 5_000, 15_000).map_err(|error| trace.windows(Phase::Open, error))?;
        } else {
            let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 60_000);
        }
        let host_w = HSTRING::from(host_s.as_str());
        let connect = Handle(WinHttpConnect(session.0, &host_w, uc.nPort, 0));
        if connect.0.is_null() {
            return Err(trace.windows(Phase::Connect, windows::core::Error::from_win32()));
        }
        let path_w = HSTRING::from(String::from_utf16_lossy(&path[..uc.dwUrlPathLength as usize]).as_str());
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let method = if body.is_some() { w!("POST") } else { w!("GET") };
        let request = Handle(WinHttpOpenRequest(connect.0, method, &path_w, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags));
        if request.0.is_null() {
            return Err(trace.windows(Phase::Open, windows::core::Error::from_win32()));
        }
        let expected_code = if let Some(body) = body {
            let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&policy)).map_err(|error| trace.windows(Phase::Open, error))?;
            let headers: Vec<u16> = "Content-Type: text/plain; charset=utf-8\r\n".encode_utf16().collect();
            let size = body.len() as u32;
            WinHttpSendRequest(request.0, Some(&headers), Some(body.as_ptr().cast()), size, size, 0).map_err(|error| trace.windows(Phase::Send, error))?;
            201
        } else {
            if !extra.is_empty() {
                let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
                WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&policy)).map_err(|error| trace.windows(Phase::Open, error))?;
            }
            let headers: Vec<u16> = format!("Accept: {accept}\r\n{extra}").encode_utf16().collect();
            WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(|error| trace.windows(Phase::Send, error))?;
            200
        };
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|error| trace.windows(Phase::Receive, error))?;
        let mut code = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut u32 as *mut _), &mut len, std::ptr::null_mut()).map_err(|error| trace.windows(Phase::Receive, error))?;
        trace.status = u16::try_from(code).ok().filter(|code| (100..=599).contains(code));
        if code != expected_code {
            trace.failure = Some(Failure::Http);
            return Err(crate::lang::tf("the server answered {code}", &[&(code)]));
        }
        if body.is_some() {
            return Ok(());
        }
        let mut buffer = [0u8; 16 * 1024];
        let mut remaining = max;
        loop {
            let size = buffer.len().min(remaining.saturating_add(1));
            let mut read = 0u32;
            WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), size as u32, &mut read).map_err(|error| trace.windows(Phase::Read, error))?;
            if read == 0 {
                break;
            }
            remaining = remaining.checked_sub(read as usize).ok_or_else(|| { trace.failure = Some(Failure::TooLarge); crate::lang::t("the download is too big") })?;
            out.write_all(&buffer[..read as usize]).map_err(|error| { trace.failure = Some(Failure::Write); error.to_string() })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    #[test]
    fn support_log_posts_utf8_and_requires_created_without_following_redirects() {
        let report = "Test brightness event – Windows";
        for response in [
            "HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/elsewhere\r\nContent-Length: 0\r\n\r\n",
        ] {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let url = format!("http://{}/v1/reports", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut incoming = BufReader::new(&mut socket);
                let mut first = String::new();
                incoming.read_line(&mut first).unwrap();
                assert_eq!(first, "POST /v1/reports HTTP/1.1\r\n");
                let mut content_length = None;
                let mut correct_type = false;
                for line in incoming.by_ref().lines() {
                    let line = line.unwrap().to_ascii_lowercase();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(length) = line.strip_prefix("content-length: ") {
                        content_length = Some(length.parse::<usize>().unwrap());
                    }
                    correct_type |= line == "content-type: text/plain; charset=utf-8";
                }
                assert!(correct_type);
                assert_eq!(content_length, Some(report.len()));
                let mut body = vec![0; report.len()];
                incoming.read_exact(&mut body).unwrap();
                assert_eq!(body, report.as_bytes());
                socket.write_all(response.as_bytes()).unwrap();
            });
            let result = post_support_log(&url, report);
            if response.contains("201 Created") {
                assert_eq!(result, Ok(()));
            } else {
                assert_eq!(result, Err("the server answered 307".into()));
            }
            server.join().unwrap();
        }
    }
}

//! Leftovers of an Otterium that did not close cleanly: its page engine
//! (WebView2) can stay in memory without a window. A new start with other
//! engine settings (another VPN port) then fails with "the group or resource
//! is not in the correct state". Such leftovers are closed before the
//! browser starts, but only when no other Otterium is running.

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE,
    };

    #[repr(C)]
    struct UnicodeString {
        length: u16,
        max: u16,
        buffer: *const u16,
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(process: HANDLE, class: u32, info: *mut u8, len: u32, ret: *mut u32) -> i32;
    }

    fn command_line(h: HANDLE) -> Option<String> {
        // ProcessCommandLineInformation (Windows 8.1 and later).
        let mut buf = vec![0u8; 65536];
        let mut ret = 0u32;
        let status = unsafe { NtQueryInformationProcess(h, 60, buf.as_mut_ptr(), buf.len() as u32, &mut ret) };
        if status < 0 {
            return None;
        }
        let us = unsafe { &*(buf.as_ptr() as *const UnicodeString) };
        if us.buffer.is_null() {
            return None;
        }
        let chars = unsafe { std::slice::from_raw_parts(us.buffer, (us.length / 2) as usize) };
        Some(String::from_utf16_lossy(chars))
    }

    fn image_path(h: HANDLE) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows_core::PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    fn processes() -> Vec<(u32, String)> {
        let mut out = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_ascii_lowercase()));
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    pub fn run(identifier: &str) {
        let me = std::process::id();
        let list = processes();
        let my_name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
            .unwrap_or_else(|| "otterium.exe".into());
        // Another Otterium is running: its engine is not a leftover.
        if list.iter().any(|(pid, name)| *pid != me && *name == my_name) {
            return;
        }
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default().to_ascii_lowercase();
        let data_dir = format!("{local}\\{identifier}\\").to_ascii_lowercase();
        let core = format!("{local}\\{identifier}\\xray\\xray.exe").to_ascii_lowercase();
        let exe_arg = format!("--webview-exe-name={my_name}");
        for (pid, name) in list {
            let engine = name == "msedgewebview2.exe";
            let vpn = name == "xray.exe";
            if !engine && !vpn {
                continue;
            }
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid) else { continue };
                let ours = if engine {
                    command_line(h).is_some_and(|c| {
                        let c = c.to_ascii_lowercase();
                        c.contains(&data_dir) && c.contains(&exe_arg)
                    })
                } else {
                    image_path(h).is_some_and(|p| p.to_ascii_lowercase() == core)
                };
                if ours {
                    let _ = TerminateProcess(h, 1);
                }
                let _ = CloseHandle(h);
            }
        }
        // Give Windows a moment to release the engine's data folder.
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// Closes leftover engine and VPN core processes of an earlier Otterium.
pub fn stale_processes(identifier: &str) {
    #[cfg(windows)]
    imp::run(identifier);
    #[cfg(not(windows))]
    let _ = identifier;
}

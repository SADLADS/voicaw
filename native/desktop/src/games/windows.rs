//! From Windows' list of what's running.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::path::PathBuf;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

use super::Process;

pub fn places() -> Vec<PathBuf> {
    let steam = windows_registry::CURRENT_USER.open(r"Software\Valve\Steam");
    let steam = steam.and_then(|steam| steam.get_string("SteamPath")).ok();
    let usual = [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"];
    steam.into_iter().map(PathBuf::from).chain(usual.map(PathBuf::from)).collect()
}

/// Closed when it's dropped.
struct Held(HANDLE);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn processes() -> Vec<Process> {
    let Ok(all) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }).map(Held) else {
        return Vec::new();
    };
    let mut one =
        PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut processes = Vec::new();
    let mut is_one = unsafe { Process32FirstW(all.0, &raw mut one) }.is_ok();
    while is_one {
        let id = one.th32ProcessID;
        let path = place(id);
        let name = path.is_none().then(|| {
            let end = one.szExeFile.iter().position(|it| *it == 0).unwrap_or(one.szExeFile.len());
            String::from_utf16_lossy(&one.szExeFile[..end])
        });
        processes.push(Process { id, app: None, paths: path.into_iter().collect(), name });
        is_one = unsafe { Process32NextW(all.0, &raw mut one) }.is_ok();
    }
    processes
}

/// None if it may not be known.
fn place(process: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) };
    let process = Held(process.ok()?);
    // The longest there can be.
    let mut path = vec![0; 32768];
    let mut length = path.len() as u32;
    let into = PWSTR(path.as_mut_ptr());
    unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, into, &raw mut length) }
        .ok()?;
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

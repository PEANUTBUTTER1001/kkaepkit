#![windows_subsystem = "windows"]
use kkaepkit::{PORT, Result, platform, root, state::State, tls};
use std::{
    net::{Ipv4Addr, TcpListener},
    os::windows::process::CommandExt,
    process::Command,
    sync::{Arc, Mutex},
};
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

fn address() -> Result<Ipv4Addr> {
    let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let out=Command::new(shell).args(["-NoProfile","-NonInteractive","-Command",
 "Get-NetConnectionProfile -NetworkCategory Private | Sort-Object IPv4Connectivity -Descending | ForEach-Object {Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $_.InterfaceIndex | Select-Object -ExpandProperty IPAddress}"]).creation_flags(0x08000000).output()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|s| s.trim().parse::<Ipv4Addr>().ok())
        .find(|ip| ip.is_private())
        .ok_or("No private network".into())
}
fn launch() {
    if let Ok(mut path) = std::env::current_exe() {
        path.set_file_name("kkaepkit.exe");
        let _ = Command::new(path).spawn();
    }
}
unsafe extern "system" fn handler(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_APP => {
                match l.0 as u32 {
                    WM_LBUTTONUP => launch(),
                    WM_RBUTTONUP => {
                        if let Ok(menu) = CreatePopupMenu() {
                            let _ = AppendMenuW(menu, MF_STRING, 1, w!("설정 열기"));
                            let _ = AppendMenuW(menu, MF_STRING, 2, w!("종료"));
                            let mut pos = POINT::default();
                            let _ = GetCursorPos(&mut pos);
                            let _ = SetForegroundWindow(hwnd);
                            let choice =
                                TrackPopupMenu(menu, TPM_RETURNCMD, pos.x, pos.y, None, hwnd, None)
                                    .0;
                            let _ = DestroyMenu(menu);
                            match choice {
                                1 => launch(),
                                2 => PostQuitMessage(0),
                                _ => (),
                            }
                        }
                    }
                    _ => (),
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
fn tray() -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(handler),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("KkaepKitEngine"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            w!("KkaepKit"),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(class.hInstance),
            None,
        )?;
        let mut icon = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_APP,
            hIcon: LoadIconW(None, IDI_APPLICATION)?,
            ..Default::default()
        };
        for (slot, ch) in icon.szTip.iter_mut().zip("KkaepKit".encode_utf16()) {
            *slot = ch;
        }
        Shell_NotifyIconW(NIM_ADD, &icon).ok()?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &icon);
        Ok(())
    }
}
fn start() -> Result<()> {
    // Keep the MTA alive between streams. WinRT caches agile capture factories.
    use windows::Win32::System::WinRT::*;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let result = run_engine();
    unsafe {
        RoUninitialize();
    }
    result
}
fn run_engine() -> Result<()> {
    std::fs::create_dir_all(root())?;
    let pipe = platform::server()?;
    let ip = address()?;
    let listener = TcpListener::bind((ip, PORT))?;
    let state = Arc::new(Mutex::new(State::load(ip.to_string())?));
    let (config, pc) = tls::configure(state.clone())?;
    let jobs = state.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            jobs.lock().unwrap().poll_task();
        }
    });
    let local = state.clone();
    std::thread::spawn(move || {
        let _ = platform::serve(pipe, local);
    });
    std::thread::spawn(move || tls::listen(listener, state, config, pc));
    tray()
}
fn main() {
    if let Err(e) = start() {
        let message = windows::core::HSTRING::from(format!(
            "엔진 시작 실패. 개인 네트워크, 8421 포트, 인증 정보와 중복 실행 여부를 확인해 주세요.\n{e}"
        ));
        unsafe {
            MessageBoxW(None, &message, w!("KkaepKit"), MB_ICONERROR);
        }
    }
}

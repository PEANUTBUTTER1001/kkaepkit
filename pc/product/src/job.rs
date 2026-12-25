//! One local shell, attached to a non-inheritable kill-on-close job at creation.
use crate::Result;
use std::{
    io::Read,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{Arc, Mutex},
    thread,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{JobObjects::*, Threading::*},
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

struct Attributes(LPPROC_THREAD_ATTRIBUTE_LIST);
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.0) }
    }
}
fn raw(h: &impl AsRawHandle) -> HANDLE {
    HANDLE(h.as_raw_handle())
}
pub(super) struct Process {
    job: OwnedHandle,
    process: OwnedHandle,
    tail: Arc<Mutex<Vec<u8>>>,
    reader: thread::JoinHandle<()>,
}
impl Process {
    pub fn launch(dir: &str, cmd: &str) -> Result<Self> {
        let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?)
            .join(r"System32\cmd.exe");
        let mut line: Vec<_> = format!(r#"cmd.exe /d /s /c "{cmd}""#)
            .encode_utf16()
            .chain([0])
            .collect();
        let (mut output, write) = std::io::pipe()?;
        let input = std::fs::File::open("NUL")?;
        let handles = [raw(&input), raw(&write)];
        let (job, process) = unsafe {
            let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
            let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                raw(&job),
                JobObjectExtendedLimitInformation,
                (&limit as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limit) as u32,
            )?;
            let jobs = [raw(&job)];
            let mut bytes = 0;
            let _ = InitializeProcThreadAttributeList(None, 2, None, &mut bytes);
            if bytes == 0 {
                return Err("attribute size".into());
            }
            let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(list), 2, None, &mut bytes)?;
            let _guard = Attributes(list);
            for h in handles {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
            }
            for (key, set) in [
                (PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs[..]),
                (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles[..]),
            ] {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    key as usize,
                    Some(set.as_ptr().cast()),
                    size_of_val(set),
                    None,
                    None,
                )?;
            }
            let mut si = STARTUPINFOEXW::default();
            si.lpAttributeList = list;
            si.StartupInfo.cb = size_of_val(&si) as u32;
            si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            si.StartupInfo.hStdInput = handles[0];
            si.StartupInfo.hStdOutput = handles[1];
            si.StartupInfo.hStdError = handles[1];
            let mut pi = PROCESS_INFORMATION::default();
            CreateProcessW(
                &HSTRING::from(shell.as_os_str()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                true,
                CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
                None,
                &HSTRING::from(dir),
                &si.StartupInfo,
                &mut pi,
            )?;
            let _ = CloseHandle(pi.hThread);
            (job, OwnedHandle::from_raw_handle(pi.hProcess.0))
        };
        drop(write);
        let tail = Arc::new(Mutex::new(Vec::new()));
        let buf = tail.clone();
        let reader = thread::Builder::new().spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(n) = output.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut b = buf.lock().unwrap();
                b.extend_from_slice(&chunk[..n]);
                let excess = b.len().saturating_sub(4096);
                b.drain(..excess);
            }
        })?;
        Ok(Self {
            job,
            process,
            tail,
            reader,
        })
    }
    pub fn code(&self) -> Result<Option<u32>> {
        unsafe {
            match WaitForSingleObject(raw(&self.process), 0) {
                WAIT_TIMEOUT => Ok(None),
                WAIT_OBJECT_0 => {
                    let mut code = 0;
                    GetExitCodeProcess(raw(&self.process), &mut code)?;
                    Ok(Some(code))
                }
                _ => Err("wait".into()),
            }
        }
    }
    pub fn finish(self) -> String {
        drop(self.job);
        // The pipe reaches EOF once the job's writers have exited.
        for _ in 0..20 {
            if self.reader.is_finished() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(2));
        }
        String::from_utf8_lossy(&self.tail.lock().unwrap())
            .trim()
            .to_string()
    }
}

use crate::*;
use std::{
    fs::{File, OpenOptions},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::FromRawHandle},
    path::Path,
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, Cryptography::*, *},
        Storage::FileSystem::*,
        System::Pipes::*,
    },
    core::{HSTRING, PCWSTR},
};

pub fn protect(data: &[u8], seal: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if seal {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(bytes)
    }
}
pub fn save(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("new");
    let mut f = File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    unsafe {
        MoveFileExW(
            &HSTRING::from(tmp.as_os_str()),
            &HSTRING::from(path.as_os_str()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )?;
    }
    Ok(())
}
pub fn pipe_name() -> String {
    let path: Vec<u8> = root()
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    format!(r"\\.\pipe\KkaepKit-{}", &hex(&hash(&[&path]))[..24])
}
pub fn server() -> Result<File> {
    unsafe {
        let mut desc = PSECURITY_DESCRIPTOR::default();
        // OWNER RIGHTS only, no inherited ACEs, and no remote clients.
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from("D:P(A;;GA;;;OW)"),
            SDDL_REVISION_1,
            &mut desc,
            None,
        )?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: desc.0,
            bInheritHandle: false.into(),
        };
        let pipe = CreateNamedPipeW(
            &HSTRING::from(pipe_name()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            Some(&sa),
        );
        let error = windows::core::Error::from_thread();
        let _ = LocalFree(Some(HLOCAL(desc.0)));
        if pipe.is_invalid() {
            return Err(error.into());
        }
        Ok(File::from_raw_handle(pipe.0))
    }
}
pub fn serve(mut file: File, state: state::Shared) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    let pipe = HANDLE(file.as_raw_handle());
    loop {
        unsafe {
            if let Err(e) = ConnectNamedPipe(pipe, None) {
                if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                    return Err(e.into());
                }
            }
        }
        if let Ok(request) = read(&mut file) {
            let response = state.lock().unwrap().command(&request);
            if write(&mut file, &response).is_ok() {
                let _ = unsafe { FlushFileBuffers(pipe) };
            }
        }
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
        }
    }
}
pub fn request(v: &Value) -> Result<Value> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows::Win32::System::Threading::*;
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0)
        .open(pipe_name())?;
    // Refuse a pipe created by another executable before sending any UI decisions.
    let mut pid = 0;
    let mut image = vec![0u16; 32768];
    let mut size = image.len() as u32;
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut pid)?;
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(image.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        result?;
    }
    let actual = PathBuf::from(std::ffi::OsString::from_wide(&image[..size as usize]));
    let expected = std::env::current_exe()?.with_file_name("kkaepkit-engine.exe");
    if actual.canonicalize()? != expected.canonicalize()? {
        return Err("unexpected engine".into());
    }
    write(&mut file, v)?;
    read(&mut file)
}

#[cfg(test)]
mod tests {
    #[test]
    fn protected_data_round_trip_and_damage() {
        let data = b"test-only";
        let mut sealed = super::protect(data, true).unwrap();
        assert_eq!(super::protect(&sealed, false).unwrap(), data);
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(super::protect(&sealed, false).is_err());
    }
}

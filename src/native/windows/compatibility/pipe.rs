//! A single local, message-oriented pipe. The normal host owns the server.
//! A random suffix avoids collisions. Identity comes from Windows process
//! handles at both ends, never from knowing the name or a command line.
use anyhow::{Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, *},
        Storage::FileSystem::*,
        System::{IO::*, Pipes::*, Threading::*},
    },
    core::w,
};
use zeroize::Zeroizing;

// A plan can contain 64 peers, each with up to 16 anonymous rectangles.
const SIZE: u32 = 48 * 1024;
const OPEN_MS: u32 = 5000;
const IO_MS: u32 = 550;

pub(super) fn owned(handle: HANDLE) -> Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error().into());
    }
    // SAFETY: callers pass a newly created, uniquely owned kernel handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn token(process: HANDLE) -> Result<OwnedHandle> {
    let mut access = null_mut();
    // SAFETY: process is a live handle or the current process pseudo-handle.
    ensure!(
        unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut access) } != 0,
        "token"
    );
    owned(access)
}

// The SID is contained in the same aligned allocation as TOKEN_USER.
fn token_user(token: &OwnedHandle) -> Result<Box<[usize; 32]>> {
    let mut buf = Box::new([0usize; 32]);
    let mut used = 0;
    // SAFETY: reject any failed or truncated query before reading the SID.
    ensure!(
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buf.as_mut_ptr().cast(),
                size_of_val(&*buf) as u32,
                &mut used,
            )
        } != 0
            && used as usize >= size_of::<TOKEN_USER>(),
        "token user"
    );
    Ok(buf)
}

fn word(token: &OwnedHandle, kind: TOKEN_INFORMATION_CLASS) -> Result<u32> {
    // TokenElevation needs an exact size. Even an oversized buffer can
    // return ERROR_BAD_LENGTH on Windows.
    let mut value = 0u32;
    let mut used = 0;
    let size = size_of_val(&value) as u32;
    // SAFETY: the session ID and TOKEN_ELEVATION are one DWORD each.
    ensure!(
        (kind == TokenElevation || kind == TokenSessionId)
            && unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    kind,
                    (&raw mut value).cast(),
                    size,
                    &mut used,
                )
            } != 0
            && used == size,
        "token attribute"
    );
    Ok(value)
}

pub(crate) fn elevated() -> Result<bool> {
    // SAFETY: pseudo-handle borrowed for this query only.
    Ok(word(&token(unsafe { GetCurrentProcess() })?, TokenElevation)? != 0)
}

fn image(process: HANDLE) -> Result<Vec<u16>> {
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: the capacity in UTF-16 units matches the writable buffer.
    ensure!(
        unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) } != 0,
        "image"
    );
    path.truncate(len as usize);
    Ok(path)
}

fn server_owner(pid: u32) -> Result<OwnedHandle> {
    // SAFETY: only a query handle for a local server. No process write rights.
    unsafe {
        let peer = owned(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        ))?;
        let host = peer.as_raw_handle();
        let local = GetCurrentProcess();
        ensure!(
            WaitForSingleObject(host, 0) == WAIT_TIMEOUT && image(host)? == image(local)?,
            "different executable"
        );
        let a = token(host)?;
        let b = token(local)?;
        ensure!(
            word(&a, TokenSessionId)? == word(&b, TokenSessionId)?
                && word(&a, TokenElevation)? == 0,
            "different session"
        );
        let a = token_user(&a)?;
        let b = token_user(&b)?;
        // Both buffers are aligned and live throughout EqualSid.
        ensure!(
            EqualSid(
                (*a.as_ptr().cast::<TOKEN_USER>()).User.Sid,
                (*b.as_ptr().cast::<TOKEN_USER>()).User.Sid
            ) != 0,
            "different users"
        );
        Ok(peer)
    }
}

// A hint is optional. Do not read a title or obtain an image path for a
// foreground application.
pub(in super::super) fn elevated_foreground() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut pid = 0;
    // SAFETY: Windows supplies the foreground HWND. Take a query-only
    // handle and close it immediately after checking one bit.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null()
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid == std::process::id()
        {
            return false;
        }
        owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))
            .and_then(|p| token(p.as_raw_handle()))
            .and_then(|t| word(&t, TokenElevation))
            .is_ok_and(|e| e != 0)
    }
}

pub(super) struct Pipe {
    io: OwnedHandle,
    event: OwnedHandle,
    _server: Option<OwnedHandle>,
    buffer: Zeroizing<Vec<u8>>,
}

fn name(pid: u32, suffix: &str) -> Result<Vec<u16>> {
    ensure!(
        pid != 0 && suffix.len() == 32 && suffix.bytes().all(|v| v.is_ascii_hexdigit()),
        "invalid name"
    );
    Ok(format!(r"\\.\pipe\OmniArrow.Input.{pid}.{suffix}")
        .encode_utf16()
        .chain([0])
        .collect())
}

impl Pipe {
    fn new(io: OwnedHandle, server: Option<OwnedHandle>) -> Result<Self> {
        // SAFETY: unnamed, manual-reset event for one outstanding operation.
        let event = owned(unsafe { CreateEventW(null(), 1, 0, null()) })?;
        Ok(Self {
            io,
            event,
            _server: server,
            buffer: Zeroizing::new(vec![0; SIZE as usize]),
        })
    }

    pub(super) fn bind(suffix: &str) -> Result<Self> {
        let name = name(std::process::id(), suffix)?;
        let mut sd = null_mut();
        // SAFETY: the owner-only DACL and attributes are valid through the
        // create call. The descriptor is always freed, including on failure.
        unsafe {
            ensure!(
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    w!("D:P(A;;GA;;;OW)"),
                    1,
                    &mut sd,
                    null_mut()
                ) != 0,
                "pipe ACL"
            );
            let attrs = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let file = owned(CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                SIZE,
                SIZE,
                0,
                &attrs,
            ));
            LocalFree(sd);
            Self::new(file?, None)
        }
    }

    pub(super) fn client(pid: u32, suffix: &str) -> Result<Self> {
        let name = name(pid, suffix)?;
        // SAFETY: open the fixed local pipe only. No impersonation rights
        // for the non-elevated endpoint. No data before server verification.
        unsafe {
            let file = owned(CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            ))?;
            let mut actual = 0;
            ensure!(
                GetNamedPipeServerProcessId(file.as_raw_handle(), &mut actual) != 0
                    && actual == pid,
                "server pid"
            );
            let peer = server_owner(pid)?;
            ensure!(
                SetNamedPipeHandleState(
                    file.as_raw_handle(),
                    &PIPE_READMODE_MESSAGE,
                    null(),
                    null()
                ) != 0,
                "message mode"
            );
            Self::new(file, Some(peer))
        }
    }

    pub(super) fn accept(&mut self, child: &OwnedHandle) -> Result<()> {
        self.transfer(Operation::Connect, OPEN_MS)?;
        let mut pid = 0;
        // SAFETY: compare with the live handle returned by ShellExecuteEx.
        // Keeping that handle open prevents reuse of the process identifier.
        unsafe {
            ensure!(
                GetNamedPipeClientProcessId(self.io.as_raw_handle(), &mut pid) != 0
                    && pid != 0
                    && pid == GetProcessId(child.as_raw_handle())
                    && WaitForSingleObject(child.as_raw_handle(), 0) == WAIT_TIMEOUT,
                "client pid"
            );
        }
        Ok(())
    }

    pub(super) fn receive<T: DeserializeOwned>(&mut self, first: bool) -> Result<T> {
        let n = self.transfer(Operation::Read, if first { OPEN_MS } else { IO_MS })?;
        let result = serde_json::from_slice(&self.buffer[..n]);
        self.buffer[..n].fill(0);
        Ok(result?)
    }

    pub(super) fn send(&mut self, msg: &impl Serialize) -> Result<()> {
        let mut bytes = &mut self.buffer[..];
        serde_json::to_writer(&mut bytes, msg)?;
        let len = SIZE - bytes.len() as u32;
        let sent = self.transfer(Operation::Write(len), IO_MS)?;
        self.buffer[..len as usize].fill(0);
        ensure!(sent == len as usize, "short message");
        Ok(())
    }

    fn transfer(&mut self, what: Operation, wait: u32) -> Result<usize> {
        let file = self.io.as_raw_handle();
        let mut state = OVERLAPPED {
            hEvent: self.event.as_raw_handle(),
            ..Default::default()
        };
        let mut n = 0;
        // SAFETY: one operation at a time. On timeout, cancel and join
        // that exact operation before dropping its stack or data buffers.
        unsafe {
            ensure!(ResetEvent(state.hEvent) != 0, "reset");
            let done = match what {
                Operation::Connect => ConnectNamedPipe(file, &mut state),
                Operation::Read => {
                    ReadFile(file, self.buffer.as_mut_ptr(), SIZE, null_mut(), &mut state)
                }
                Operation::Write(size) => {
                    WriteFile(file, self.buffer.as_ptr(), size, null_mut(), &mut state)
                }
            };
            if done == 0 {
                let error = GetLastError();
                if matches!(what, Operation::Connect) && error == ERROR_PIPE_CONNECTED {
                    return Ok(0);
                }
                ensure!(error == ERROR_IO_PENDING, "pipe closed");
                if WaitForSingleObject(state.hEvent, wait) != WAIT_OBJECT_0 {
                    CancelIoEx(file, &state);
                    GetOverlappedResult(file, &state, &mut n, 1);
                    anyhow::bail!("component timeout");
                }
            }
            ensure!(
                GetOverlappedResult(file, &state, &mut n, 0) != 0 && n <= SIZE,
                "transfer"
            );
        }
        Ok(n as usize)
    }
}

enum Operation {
    Connect,
    Read,
    Write(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_local_instance_and_strict_names() {
        assert!(name(0, "00000000000000000000000000000000").is_err());
        assert!(name(1, "1234").is_err());
        assert!(name(1, "0000000000000000000000000000000/").is_err());
        let suffix = "af000000000000000000000000000001";
        let mut first = Pipe::bind(suffix).unwrap();
        assert!(Pipe::bind(suffix).is_err());
        assert!(first.send(&"x".repeat(SIZE as usize + 1)).is_err());
        drop(first);
        assert!(Pipe::client(std::process::id(), suffix).is_err());
    }

    #[test]
    fn verified_pipe_ends_and_timeout_leave_no_live_read() -> Result<()> {
        let id = "af000000000000000000000000000002";
        let pid = std::process::id();
        let mut server = Pipe::bind(id)?;
        let client = Pipe::client(pid, id);
        if elevated()? {
            // CI sometimes runs as administrator. In that case even the same
            // binary must not be accepted as an ordinary server.
            assert!(client.is_err());
            return Ok(());
        }
        let mut client = client?;
        let process = server_owner(pid)?;
        server.accept(&process)?;
        server.send(&[1, 2])?;
        assert_eq!(client.receive::<[i32; 2]>(false)?, [1, 2]);
        assert!(server.transfer(Operation::Read, 15).is_err());
        client.send(&42u32)?;
        assert_eq!(server.receive::<u32>(false)?, 42);
        assert!(server.buffer.iter().all(|v| *v == 0));
        drop(client);
        assert!(server.receive::<u32>(false).is_err());
        Ok(())
    }
}

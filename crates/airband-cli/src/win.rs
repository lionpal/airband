//! Windows' own ways of doing what unix does with a user id, a socket file's mode, a process group and a signal:
//! this account's security id, a named pipe only this account can open, the moment a process started, ending one
//! outright, and a job that ends a holder's programs with it.
#![cfg(windows)]

/// Give a newly started tool a chance to answer its opening request on a
/// busy computer. Keep the child handle until we restore its priority.
pub(crate) fn opening_priority(child: &std::process::Child) -> impl Drop + '_ {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, GetPriorityClass, NORMAL_PRIORITY_CLASS, SetPriorityClass};

    struct Restore<'a>(Option<&'a std::process::Child>);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            if let Some(child) = self.0 {
                // SAFETY: this is the same borrowed child, even if its PID has been reused.
                unsafe {
                    let handle = child.as_raw_handle();
                    if GetPriorityClass(handle) == ABOVE_NORMAL_PRIORITY_CLASS {
                        SetPriorityClass(handle, NORMAL_PRIORITY_CLASS);
                    }
                }
            }
        }
    }
    // SAFETY: Child owns the process handle for the lifetime of the guard.
    let changed = unsafe {
        let handle = child.as_raw_handle();
        GetPriorityClass(handle) == NORMAL_PRIORITY_CLASS && SetPriorityClass(handle, ABOVE_NORMAL_PRIORITY_CLASS) != 0
    };
    Restore(changed.then_some(child))
}

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{FromRawHandle, RawHandle};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, FILETIME, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT, SetNamedSecurityInfoW};
use windows_sys::Win32::Security::{ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject};
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess};

/// Text as Windows takes it: wide, ending in a nul.
pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Wide text Windows wrote, up to its nul.
///
/// # Safety
/// `at` points to wide text that ends in a nul.
unsafe fn from_wide(at: *const u16) -> String {
    let mut len = 0;
    // SAFETY: the text ends in a nul, so every place read up to it is in it
    while unsafe { *at.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: the `len` places before the nul are the text
    OsString::from_wide(unsafe { std::slice::from_raw_parts(at, len) }).to_string_lossy().into_owned()
}

/// What Windows said went wrong just now, after what was being done.
fn failed(doing: &str) -> String {
    format!("{doing}: {}", std::io::Error::last_os_error())
}

/// A security id as text (`S-1-5-21-…`).
///
/// # Safety
/// `sid` is a valid security id.
unsafe fn sid_text(sid: PSID) -> Option<String> {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the id is valid; the text Windows makes is read and then given back to it
    unsafe {
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return None;
        }
        let said = from_wide(text);
        LocalFree(text.cast());
        Some(said)
    }
}

/// This account's security id, as text: what names it in a pipe's list of who may open it, and in a task that
/// starts at its sign-in.
pub(crate) fn user_sid() -> Result<String, String> {
    static SID: std::sync::OnceLock<Result<String, String>> = std::sync::OnceLock::new();
    SID.get_or_init(|| {
        // SAFETY: this process's token is opened here, read and closed
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(failed("cannot read who this program runs as"));
            }
            let user = token_user(token);
            let why = failed("cannot read this account's security id");
            CloseHandle(token);
            user.ok_or(why)
        }
    })
    .clone()
}

/// Who may open a pipe of this account's: this account and the system, and nobody else. Its owner is this account
/// too, which is how one opening it knows whose it is ([`owned_by_me`]).
struct OnlyMe {
    descriptor: PSECURITY_DESCRIPTOR,
}
impl OnlyMe {
    fn new() -> Result<OnlyMe, String> {
        let sid = user_sid()?;
        let sddl = wide(format!("O:{sid}D:P(A;;GA;;;{sid})(A;;GA;;;SY)"));
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: the text ends in a nul; the descriptor Windows makes is given back to it on drop
        if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) } == 0 {
            return Err(failed("cannot say who may open the pipe"));
        }
        Ok(OnlyMe { descriptor })
    }
    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.descriptor, bInheritHandle: 0 }
    }
}
impl Drop for OnlyMe {
    fn drop(&mut self) {
        // SAFETY: made by Windows in `new`, and given back once
        unsafe { LocalFree(self.descriptor) };
    }
}
// SAFETY: the descriptor is only read once made, and freed once
unsafe impl Send for OnlyMe {}

/// Make a file only this account can open, as mode 600 makes one on unix: its list of who may open it names this
/// account alone, and nothing it is in passes it more. For a file that holds a secret, done before any of the
/// secret is written into it.
pub(crate) fn only_me(path: &std::path::Path) -> Result<(), String> {
    let sid = user_sid()?;
    let sddl = wide(format!("D:P(A;;FA;;;{sid})"));
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the text ends in a nul; the descriptor Windows makes is read here and given back to it below
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) } == 0 {
        return Err(failed("cannot say who may open the file"));
    }
    let (mut present, mut defaulted, mut dacl): (windows_sys::core::BOOL, windows_sys::core::BOOL, *mut ACL) = (0, 0, std::ptr::null_mut());
    let name = wide(path.as_os_str());
    // SAFETY: the descriptor was made above and is valid until freed; the list it holds is read from it while it is
    let set = unsafe {
        let read = GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) != 0 && present != 0;
        let set = if read { SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), dacl, std::ptr::null()) } else { u32::MAX };
        LocalFree(descriptor);
        set
    };
    match set {
        0 => Ok(()),
        u32::MAX => Err(failed("cannot read who may open the file")),
        code => Err(format!("cannot say who may open the file: {}", std::io::Error::from_raw_os_error(code as i32))),
    }
}

/// A named pipe only this account can open, from this computer only: what a holder listens on, as a socket
/// file of mode 600 is on unix. The name is the holder's while it runs: one instance is always waiting, so no
/// other program can take the name between two connections.
pub(crate) struct PipeListener {
    name: Vec<u16>,
    only_me: OnlyMe,
    waiting: HANDLE,
}
// SAFETY: the handle is used by one thread at a time (the listener is moved to the thread that accepts)
unsafe impl Send for PipeListener {}

impl PipeListener {
    /// Listen at `name` (`\\.\pipe\…`). Fails when another program has the name already.
    pub(crate) fn open(name: &str) -> Result<PipeListener, String> {
        let only_me = OnlyMe::new()?;
        let name = wide(name);
        let waiting = instance(&name, &only_me, true).map_err(|e| format!("cannot listen on its pipe: {e}"))?;
        Ok(PipeListener { name, only_me, waiting })
    }
    /// The next connection, as a file to read its line from and write the answer to. Closing it ends the
    /// connection.
    pub(crate) fn accept(&mut self) -> std::io::Result<std::fs::File> {
        // SAFETY: the waiting instance is this listener's own and open
        let connected = unsafe { ConnectNamedPipe(self.waiting, std::ptr::null_mut()) } != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        if !connected {
            return Err(std::io::Error::last_os_error());
        }
        // the next one waits before this one is handed on: the name is never free
        let next = instance(&self.name, &self.only_me, false)?;
        let this = std::mem::replace(&mut self.waiting, next);
        // SAFETY: the handle is open, and from here the file is its only owner
        Ok(unsafe { std::fs::File::from_raw_handle(this as RawHandle) })
    }
}
impl Drop for PipeListener {
    fn drop(&mut self) {
        // SAFETY: the waiting instance is this listener's own
        unsafe { CloseHandle(self.waiting) };
    }
}

/// A named pipe only this account can open, from this computer only, for the tower's own async code: what the
/// tower hears a session's news on. Each instance takes one connection; the next is made before one is handed on.
pub(crate) struct Pipes {
    name: String,
    only_me: OnlyMe,
}

impl Pipes {
    /// The first instance at `name` (`\\.\pipe\…`). Fails when another program has the name already.
    pub(crate) fn open(name: &str) -> Result<(Pipes, tokio::net::windows::named_pipe::NamedPipeServer), String> {
        let pipes = Pipes { name: name.to_string(), only_me: OnlyMe::new()? };
        let first = pipes.instance(true).map_err(|e| format!("cannot listen on its pipe: {e}"))?;
        Ok((pipes, first))
    }
    /// Another instance, to wait for the next connection.
    pub(crate) fn next(&self) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
        self.instance(false)
    }
    fn instance(&self, first: bool) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
        let mut attributes = self.only_me.attributes();
        // SAFETY: the attributes and the descriptor they point to outlive the call
        unsafe { tokio::net::windows::named_pipe::ServerOptions::new().first_pipe_instance(first).reject_remote_clients(true).create_with_security_attributes_raw(&self.name, (&raw mut attributes).cast()) }
    }
}
// SAFETY: the descriptor is only read once made (`OnlyMe`)
unsafe impl Sync for OnlyMe {}

/// One instance of the pipe, waiting for a connection.
fn instance(name: &[u16], only_me: &OnlyMe, first: bool) -> std::io::Result<HANDLE> {
    let attributes = only_me.attributes();
    let mode = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
    /// The size asked for each way's buffer, in bytes.
    const BUFFER: u32 = 64 * 1024;
    // SAFETY: the name ends in a nul, and the attributes and the descriptor they point to outlive the call
    let pipe = unsafe { CreateNamedPipeW(name.as_ptr(), mode, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, BUFFER, BUFFER, 0, &attributes) };
    if pipe == INVALID_HANDLE_VALUE { Err(std::io::Error::last_os_error()) } else { Ok(pipe) }
}

/// Whether the pipe at the other end of `handle` is this account's: a pipe whose name another account took first
/// is never told anything. Its owner says so; a program run as administrator makes what it makes owned by the
/// administrators, and then the account the program at the other end runs as is asked.
pub(crate) fn owned_by_me(handle: RawHandle) -> bool {
    /// The administrators of this computer, as an owner.
    const ADMINISTRATORS: &str = "S-1-5-32-544";
    let Ok(me) = user_sid() else { return false };
    let mut owner: PSID = std::ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the handle is open; the owner points into the descriptor Windows makes, which is given back after
    let whose = unsafe {
        if GetSecurityInfo(handle as HANDLE, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, &mut owner, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut descriptor) != 0 {
            return false;
        }
        let whose = sid_text(owner);
        LocalFree(descriptor);
        whose
    };
    match whose.as_deref() {
        Some(w) if w == me => true,
        Some(ADMINISTRATORS) => server_runs_as(handle).is_some_and(|w| w == me),
        _ => false,
    }
}

/// The process serving the other end of an open named pipe, as Windows identifies it.
pub(crate) fn pipe_server_pid(handle: RawHandle) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: the caller holds the open pipe and pid is writable.
    (unsafe { GetNamedPipeServerProcessId(handle as HANDLE, &mut pid) } != 0).then_some(pid)
}

/// The account the program at the other end of a pipe runs as.
fn server_runs_as(handle: RawHandle) -> Option<String> {
    let pid = pipe_server_pid(handle)?;
    // SAFETY: the pipe handle is open; the process and its token are opened here, read and closed
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        CloseHandle(process);
        if opened == 0 {
            return None;
        }
        let user = token_user(token);
        CloseHandle(token);
        user
    }
}

/// The account a token is of, as text.
///
/// # Safety
/// `token` is open with `TOKEN_QUERY`.
unsafe fn token_user(token: HANDLE) -> Option<String> {
    let mut len = 0u32;
    // SAFETY: asked how long the user record is, then read into a buffer of that size (of u64s, so it is aligned)
    unsafe {
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        if GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) == 0 {
            return None;
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        sid_text(user.User.Sid)
    }
}

/// When process `pid` started, as Windows keeps it (a FILETIME: tenths of a microsecond since 1601, UTC). None
/// when there is no such process, or it cannot be asked.
pub(crate) fn started(pid: u32) -> Option<u64> {
    // SAFETY: the handle is opened here, asked its times and closed
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let asked = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        CloseHandle(process);
        (asked != 0).then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// How many seconds east of UTC this computer's clock is at moment `at` (seconds since 1970), as Windows turns a
/// time into its local one. Nought when it cannot be asked.
pub(crate) fn zone_offset(at: u64) -> i64 {
    /// Tenths of a microsecond from 1601 to 1970.
    const AT_1970: u64 = 116_444_736_000_000_000;
    let ticks = at.saturating_mul(10_000_000).saturating_add(AT_1970);
    let utc = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut local = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: both are FILETIMEs of this frame's own
    if unsafe { windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime(&utc, &mut local) } == 0 {
        return 0;
    }
    let local = (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime);
    (local as i64 - ticks as i64) / 10_000_000
}

/// End process `pid` outright: Windows has no way to ask a program with no window of its own to finish.
pub(crate) fn terminate(pid: u32) {
    // SAFETY: the handle is opened here, used once and closed
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !process.is_null() {
            TerminateProcess(process, 1);
            CloseHandle(process);
        }
    }
}

/// Put this process in a job of its own that ends every process in it when this one ends: the programs a holder
/// starts, and theirs, go with it, as a process group is ended on unix. A program may still leave the job when
/// it starts one apart (`CREATE_BREAKAWAY_FROM_JOB`). The job lasts as long as this process does.
pub(crate) fn end_with_me() -> Result<(), String> {
    // SAFETY: the job is made here, set, and this process put in it; its handle is left open on purpose, so it
    // closes, and the job ends its processes, only when this process ends
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(failed("cannot make a job"));
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        if SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) == 0 {
            let why = failed("cannot set up a job");
            CloseHandle(job);
            return Err(why);
        }
        if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            let why = failed("cannot join a job");
            CloseHandle(job);
            return Err(why);
        }
    }
    Ok(())
}

/// The machine's own id, as Windows keeps it (`MachineGuid` under `HKLM\SOFTWARE\Microsoft\Cryptography`), read from
/// the registry's 64-bit view by the system call for it. Nothing when it cannot be read.
pub(crate) fn machine_guid() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW};
    let (key, name) = (wide(r"SOFTWARE\Microsoft\Cryptography"), wide("MachineGuid"));
    // a GUID in its usual form is 36 characters; room for that and its ending
    let mut text = [0u16; 64];
    let mut bytes = std::mem::size_of_val(&text) as u32;
    // SAFETY: `key` and `name` are NUL-terminated and outlive the call; `text` holds `bytes` bytes, which the call
    // writes no more than, and it says in `bytes` how many it wrote.
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut bytes) };
    if read != 0 {
        return None;
    }
    let chars = (bytes as usize / 2).min(text.len());
    // what it wrote ends with a NUL
    let text = String::from_utf16_lossy(&text[..chars]);
    Some(text.trim_end_matches('\0').trim().to_string()).filter(|t| !t.is_empty())
}

/// This computer's host name as he set it in Windows' settings (the DNS host name, in the case he gave it, not
/// the upper-cased NetBIOS one), by the system call for it. Nothing when Windows gives none.
pub(crate) fn host_name() -> Option<String> {
    use windows_sys::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
    // a DNS host name is at most 63 characters; room for that and its ending
    let mut text = [0u16; 256];
    let mut len = text.len() as u32;
    // SAFETY: `text` holds `len` wide characters, which the call writes no more than (with its NUL), and it says
    // in `len` how many it wrote, without the NUL.
    if unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, text.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    let name = String::from_utf16_lossy(&text[..(len as usize).min(text.len())]);
    Some(name.trim().to_string()).filter(|n| !n.is_empty())
}

/// The processes this one runs under, its parent first, as Windows' list of processes has them. Windows keeps
/// the number of a parent that has ended, and may give it to a later process: a "parent" that started after its
/// child is such a one, and ends the chain.
pub(crate) fn ancestors() -> Vec<u32> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut parents = std::collections::HashMap::new();
    // SAFETY: the snapshot is taken here, walked with an entry sized as the call asks, and closed
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    let mut chain = Vec::new();
    let mut at = std::process::id();
    while let Some(&parent) = parents.get(&at) {
        // the system's own processes, one seen already, or a number taken again since the parent ended, end it
        let later = matches!((started(parent), started(at)), (Some(p), Some(c)) if p > c);
        if parent <= 4 || later || chain.contains(&parent) || chain.len() > 64 {
            break;
        }
        chain.push(parent);
        at = parent;
    }
    chain
}

/// Put process `pid` in a job of its own that ends it when this process ends, however this process ends: the
/// job's handle is left open on purpose, and Windows closes it, and ends the job's processes, only then.
pub(crate) fn ends_with_me(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::PROCESS_SET_QUOTA;
    // SAFETY: the job and the process's handle are opened here; the process's is closed, the job's kept
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(failed("cannot make a job"));
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) == 0 {
            let why = failed("cannot set up a job");
            CloseHandle(job);
            return Err(why);
        }
        let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            let why = failed("cannot open the process");
            CloseHandle(job);
            return Err(why);
        }
        let put = AssignProcessToJobObject(job, process);
        let why = (put == 0).then(|| failed("cannot put it in a job"));
        CloseHandle(process);
        if let Some(why) = why {
            CloseHandle(job);
            return Err(why);
        }
    }
    Ok(())
}

/// Windows reports readers too, including the tower while it checks which
/// conversations are open. Keep track of those separately from the CLI.
pub(crate) fn agy_using(path: &std::path::Path) -> Option<(u32, bool)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Wdk::Storage::FileSystem::{FileProcessIdsUsingFileInformation, NtQueryInformationFile};

    let file = airband_io::files::for_reading(path).ok()?;
    // A ULONG count followed by pointer-aligned ULONG_PTR process ids.
    let mut users = [0usize; 16];
    // SAFETY: both output buffers live through the synchronous query and have the given sizes.
    let status = unsafe {
        let mut io = std::mem::zeroed();
        NtQueryInformationFile(file.as_raw_handle(), &mut io, users.as_mut_ptr().cast(), std::mem::size_of_val(&users) as u32, FileProcessIdsUsingFileInformation)
    };
    if status < 0 { return None; }
    let count = users[0] & u32::MAX as usize;
    let others = users.get(1..)?.get(..count)?.iter().copied().filter(|&p| p != std::process::id() as usize);
    agy_process(others, is_agy)
}

fn agy_process(users: impl Iterator<Item = usize>, identify: impl Fn(u32) -> Option<bool>) -> Option<(u32, bool)> {
    let mut owner = None;
    let mut shared = false;
    for user in users {
        let pid = u32::try_from(user).ok()?;
        if identify(pid)? {
            if owner.is_some_and(|other| other != pid) { return None; }
            owner = Some(pid);
        } else {
            shared = true;
        }
    }
    owner.map(|pid| (pid, shared))
}

fn is_agy(pid: u32) -> Option<bool> {
    use windows_sys::Win32::System::Threading::QueryFullProcessImageNameW;
    let mut image = [0u16; 1024];
    let mut len = image.len() as u32;
    // SAFETY: the handle is checked and closed here, and the name buffer holds len wide characters.
    let found = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() { return None; }
        let found = QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut len);
        CloseHandle(process);
        found
    };
    if found == 0 { return None; }
    let image = OsString::from_wide(&image[..len as usize]);
    Some(std::path::Path::new(&image).file_name()?.eq_ignore_ascii_case("agy.exe"))
}

#[test]
fn a_presence_reader_is_not_a_second_cli() {
    let owner = |pids: &[usize]| agy_process(pids.iter().copied(), |pid| match pid {
        1 | 2 => Some(true),
        3 => Some(false),
        _ => None,
    });
    assert_eq!(owner(&[1]), Some((1, false)));
    assert_eq!(owner(&[3, 1, 1]), Some((1, true)));
    assert_eq!(owner(&[1, 3]), Some((1, true)));
    assert_eq!(owner(&[3]), None);
    assert_eq!(owner(&[1, 2]), None);
    assert_eq!(owner(&[1, 4]), None);
}

/// Arguments of the running process. The kernel copies its counted command line into our buffer.
pub(crate) fn process_args(pid: u32) -> Option<Vec<String>> {
    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
    use windows_sys::Win32::Foundation::UNICODE_STRING;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    // SAFETY: the handle and the two allocations are owned here. The system-reported string is
    // checked against the returned allocation before being read and NUL-terminated for Windows' parser.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() { return None; }
        let mut len = 0;
        NtQueryInformationProcess(process, ProcessCommandLineInformation, std::ptr::null_mut(), 0, &mut len);
        if !(size_of::<UNICODE_STRING>()..=131072).contains(&(len as usize)) {
            CloseHandle(process);
            return None;
        }
        let mut buf = vec![0usize; (len as usize).div_ceil(size_of::<usize>())];
        let status = NtQueryInformationProcess(process, ProcessCommandLineInformation, buf.as_mut_ptr().cast(), len, &mut len);
        CloseHandle(process);
        if status < 0 { return None; }
        let text = &*buf.as_ptr().cast::<UNICODE_STRING>();
        let at = text.Buffer as usize;
        if at < buf.as_ptr() as usize || !at.is_multiple_of(2) || !text.Length.is_multiple_of(2) || at.checked_add(text.Length as usize)? > buf.as_ptr_range().end as usize {
            return None;
        }
        let wide: Vec<_> = std::slice::from_raw_parts(text.Buffer, usize::from(text.Length) / 2).iter().copied().chain([0]).collect();
        let mut n = 0;
        let argv = CommandLineToArgvW(wide.as_ptr(), &mut n);
        if argv.is_null() { return None; }
        let args = std::slice::from_raw_parts(argv, n as usize).iter().skip(1).map(|arg| from_wide(*arg)).collect();
        LocalFree(argv.cast());
        Some(args)
    }
}

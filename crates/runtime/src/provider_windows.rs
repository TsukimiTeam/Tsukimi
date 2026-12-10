use std::{
    collections::BTreeMap,
    io,
    mem::size_of,
    net::Ipv4Addr,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
    time::Duration,
};

use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    process::{Child, Command},
};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::{
    Foundation::*,
    NetworkManagement::IpHelper::*,
    Networking::WinSock::AF_INET,
    System::{JobObjects::*, Threading::*},
};

use crate::{
    Result, RuntimeError,
    storage::{SecureDir, external_file, random_id},
};

pub(super) fn configure(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

pub(super) fn process_path(path: &Path) -> PathBuf {
    if let Some(Component::Prefix(prefix)) = path.components().next()
        && let Prefix::VerbatimDisk(drive) = prefix.kind()
    {
        return path.components().skip(2).fold(
            PathBuf::from(format!("{}:\\", char::from(drive))),
            |current, component| current.join(component),
        );
    }
    path.to_owned()
}
pub(super) struct Group(OwnedHandle);
impl Group {
    pub(super) fn attach(child: &Child) -> io::Result<Self> {
        unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let handle = OwnedHandle::from_raw_handle(handle);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
                || AssignProcessToJobObject(
                    handle.as_raw_handle(),
                    child
                        .raw_handle()
                        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Child exited"))?,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(handle))
        }
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
    }
}

pub(crate) async fn verify_tcp(stream: &TcpStream, pid: u32) -> Result<()> {
    for observation in 0..4 {
        if tcp_row_matches(stream, pid)? {
            return Ok(());
        }
        if observation < 3 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
    Err(RuntimeError::new(
        "TCP_OWNER_UNAVAILABLE",
        "The provider's exact loopback connection could not be observed",
    ))
}

fn tcp_row_matches(stream: &TcpStream, pid: u32) -> Result<bool> {
    let local = stream.local_addr()?;
    let remote = stream.peer_addr()?;
    let mut size = 0;
    unsafe {
        GetExtendedTcpTable(
            null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    };
    if size == 0 || size > 16 * 1024 * 1024 {
        return Err(RuntimeError::new(
            "TCP_OWNER_UNAVAILABLE",
            "Cannot inspect provider loopback socket ownership",
        ));
    }
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    let status = unsafe {
        GetExtendedTcpTable(
            buffer.as_mut_ptr().cast(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    };
    if status != NO_ERROR {
        return Err(io::Error::from_raw_os_error(status as i32).into());
    }
    let count = buffer[0] as u32 as usize;
    let offset = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
    if size as usize > buffer.len() * size_of::<u64>()
        || (size as usize).saturating_sub(offset) / size_of::<MIB_TCPROW_OWNER_PID>() < count
    {
        return Err(RuntimeError::new(
            "TCP_OWNER_UNAVAILABLE",
            "Invalid loopback socket ownership table",
        ));
    }
    let rows = unsafe {
        std::slice::from_raw_parts(
            buffer
                .as_ptr()
                .cast::<u8>()
                .add(offset)
                .cast::<MIB_TCPROW_OWNER_PID>(),
            count,
        )
    };
    let candidates = rows.iter().filter(|row| {
        row.dwState == MIB_TCP_STATE_ESTAB as u32
            && Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()) == Ipv4Addr::LOCALHOST
            && Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes()) == Ipv4Addr::LOCALHOST
            && u16::from_be(row.dwLocalPort as u16) == remote.port()
            && u16::from_be(row.dwRemotePort as u16) == local.port()
    });
    let mut verified = false;
    for row in candidates {
        if row.dwOwningPid != pid {
            return Err(RuntimeError::new(
                "TCP_OWNER_MISMATCH",
                "Loopback provider connection belongs to a different process",
            ));
        }
        verified = true;
    }
    Ok(verified)
}

#[cfg(test)]
#[tokio::test]
async fn established_loopback_requires_the_expected_owner_before_io() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let (client, _server) = tokio::try_join!(
        TcpStream::connect(listener.local_addr().unwrap()),
        listener.accept()
    )
    .unwrap();
    verify_tcp(&client, std::process::id()).await.unwrap();
    assert_eq!(
        verify_tcp(&client, 0).await.unwrap_err().code,
        "TCP_OWNER_MISMATCH"
    );
}

async fn request(stream: &mut BufReader<TcpStream>, parts: &[&str]) -> Result<String> {
    let mut payload = format!("*{}\r\n", parts.len());
    for part in parts {
        payload.push_str(&format!("${}\r\n{}\r\n", part.len(), part));
    }
    stream.get_mut().write_all(payload.as_bytes()).await?;
    stream.get_mut().flush().await?;
    let mut header = Vec::new();
    loop {
        let byte = stream.read_u8().await?;
        header.push(byte);
        if header.ends_with(b"\r\n") {
            break;
        }
        if header.len() > 8192 {
            return Err(RuntimeError::new(
                "REDIS_PROTOCOL",
                "Redis response header exceeded limit",
            ));
        }
    }
    let header = String::from_utf8(header)
        .map_err(|_| RuntimeError::new("REDIS_PROTOCOL", "Redis returned invalid UTF-8"))?;
    if let Some(length) = header.strip_prefix('$') {
        let length: usize = length
            .trim()
            .parse()
            .map_err(|_| RuntimeError::new("REDIS_PROTOCOL", "Redis bulk length is invalid"))?;
        if length > 1024 * 1024 {
            return Err(RuntimeError::new(
                "REDIS_PROTOCOL",
                "Redis bulk response exceeded limit",
            ));
        }
        let mut bytes = vec![0; length + 2];
        stream.read_exact(&mut bytes).await?;
        if !bytes.ends_with(b"\r\n") {
            return Err(RuntimeError::new(
                "REDIS_PROTOCOL",
                "Redis bulk terminator is invalid",
            ));
        }
        String::from_utf8(bytes[..length].to_vec())
            .map_err(|_| RuntimeError::new("REDIS_PROTOCOL", "Redis bulk encoding is invalid"))
    } else {
        Ok(header.trim().to_owned())
    }
}

pub(super) async fn redis_health(
    executable: &Path,
    scratch: &SecureDir,
    cancel: CancellationToken,
) -> Result<BTreeMap<String, serde_json::Value>> {
    let _executable = external_file(executable)?;
    let data = scratch.child("持久化 数据", true, false)?;
    let credential = random_id()?;
    let value = format!("月见 Redis {}", random_id()?);
    let mut process_identities = Vec::new();
    for cycle in 0..2 {
        if cancel.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        let reserve = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = reserve.local_addr()?.port();
        drop(reserve);
        let configuration = format!(
            "bind 127.0.0.1\nport {port}\nprotected-mode yes\nrequirepass {credential}\ndaemonize no\nloglevel warning\nsave \"\"\nappendonly no\ndbfilename health.rdb\ndir \"./持久化 数据\"\n"
        );
        let mut command = super::command(executable, &scratch.path);
        command
            .arg("-")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let mut child = command.spawn()?;
        let _group = Group::attach(&child)?;
        let pid = child
            .id()
            .ok_or_else(|| RuntimeError::new("REDIS_EXIT", "Redis exited before health"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| RuntimeError::new("REDIS_STDIN", "Redis config input unavailable"))?;
        stdin.write_all(configuration.as_bytes()).await?;
        stdin.shutdown().await?;
        drop(stdin);
        let work = async {
            let socket = loop {
                if child.try_wait()?.is_some() {
                    return Err(RuntimeError::new(
                        "REDIS_EXIT",
                        "Redis exited before binding its private port",
                    ));
                }
                match TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await {
                    Ok(stream) => break stream,
                    Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                }
            };
            verify_tcp(&socket, pid).await?;
            socket.set_nodelay(true)?;
            let mut stream = BufReader::new(socket);
            if !request(&mut stream, &["PING"])
                .await?
                .starts_with("-NOAUTH")
            {
                return Err(RuntimeError::new(
                    "REDIS_AUTH",
                    "Redis accepted unauthenticated access",
                ));
            }
            if request(&mut stream, &["AUTH", &credential]).await? != "+OK"
                || request(&mut stream, &["PING"]).await? != "+PONG"
            {
                return Err(RuntimeError::new(
                    "REDIS_AUTH",
                    "Redis authentication/health failed",
                ));
            }
            let info = request(&mut stream, &["INFO", "server"]).await?;
            let reported_pid = info
                .lines()
                .find_map(|line| line.trim().strip_prefix("process_id:"))
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|value| *value > 0)
                .ok_or_else(|| {
                    RuntimeError::new(
                        "REDIS_IDENTITY",
                        "Redis did not report a valid process identifier",
                    )
                })?;
            process_identities
                .push(json!({"windowsProcessId":pid,"redisReportedProcessId":reported_pid}));
            if cycle == 0
                && request(&mut stream, &["SET", "tsukimi:health", &value]).await? != "+OK"
            {
                return Err(RuntimeError::new(
                    "REDIS_WRITE",
                    "Redis private health write failed",
                ));
            }
            if request(&mut stream, &["GET", "tsukimi:health"]).await? != value {
                return Err(RuntimeError::new(
                    "REDIS_PERSISTENCE",
                    "Redis private value did not survive the expected restart",
                ));
            }
            let payload = b"*2\r\n$8\r\nSHUTDOWN\r\n$4\r\nSAVE\r\n";
            stream.get_mut().write_all(payload).await?;
            stream.get_mut().flush().await?;
            drop(stream);
            let status = child.wait().await?;
            if !status.success() {
                return Err(RuntimeError::new(
                    "REDIS_EXIT",
                    "Redis cooperative shutdown failed",
                ));
            }
            let rdb = data.read_small("health.rdb", 1024 * 1024)?;
            if !rdb.starts_with(b"REDIS") {
                return Err(RuntimeError::new(
                    "REDIS_PERSISTENCE",
                    "Redis did not write an RDB file to its private data directory",
                ));
            }
            Ok(())
        };
        let result = tokio::select! {_=cancel.cancelled()=>Err(RuntimeError::cancelled()),result=tokio::time::timeout(Duration::from_secs(20),work)=>result.unwrap_or_else(|_|Err(RuntimeError::new("REDIS_TIMEOUT","Redis private health cycle timed out")))};
        if result.is_err() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        result?;
    }
    let mut result = BTreeMap::new();
    result.insert("processIdentities".into(), json!(process_identities));
    for key in [
        "tcpOwnerVerified",
        "anonymousRejected",
        "authenticatedPing",
        "privateWriteRead",
        "rdbRestartRead",
        "cooperativeShutdown",
    ] {
        result.insert(key.into(), json!(true));
    }
    Ok(result)
}

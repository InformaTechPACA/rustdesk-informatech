//! InformaTech C1 (R6, R20): the request window lives only in a `--cm` that the service started itself, in the
//! active Windows session, and a click counts only on that `--cm`'s pipe.
//!
//! Upstream joins any `_cm` pipe already there (named pipes are global to the machine, so maybe another user's),
//! and starts `--cm` without keeping its process. Here the service starts `--cm --informatech-cm <one-time number>`
//! in its own session, which must be the active one, and keeps the process handle (so its pid cannot be reused
//! under it). On every pipe it serves, that `--cm` speaks first: {number, its own pid}. The service checks the
//! number, the pid against the handle it holds, that this process still runs, in the active session, from the same
//! exe. Anything else: the pipe is dropped, no window is shown, nothing from it is read.
//!
//! Accepted (Scylla 21/12): a program running in the client's own Windows account can read the number from the
//! `--cm` command line, and so can click for them.

use crate::ipc::Data;

/// The `--cm` argument that carries the one-time number.
pub(crate) const ARG: &str = "--informatech-cm";
/// How long the service waits for the first message on a pipe.
#[cfg(windows)]
const PREMIER_MESSAGE_MS: u64 = 2000;

/// The number given after `ARG` in these arguments: 32 lowercase hex digits, nothing else.
pub(crate) fn numero_dans(args: &[String]) -> Option<String> {
    let i = args.iter().position(|a| a == ARG)?;
    let n = args.get(i + 1)?;
    (n.len() == 32 && n.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then(|| n.clone())
}

/// The `--cm` side: what it sends first on each pipe, if the service gave it a number.
pub(crate) fn presentation() -> Option<Data> {
    let args: Vec<String> = std::env::args().collect();
    numero_dans(&args).map(|nonce| Data::InformatechCm {
        nonce,
        pid: std::process::id(),
    })
}

/// The service side: the first message is the one the `--cm` it started must send. Compared in constant time.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn presentation_valide(recu: &Data, nonce_attendu: &str, pid_attendu: u32) -> bool {
    let Data::InformatechCm { nonce, pid } = recu else {
        return false;
    };
    if nonce_attendu.is_empty() || nonce.len() != nonce_attendu.len() || pid_attendu == 0 {
        return false;
    }
    let ecart = nonce
        .bytes()
        .zip(nonce_attendu.bytes())
        .fold(0u8, |e, (a, b)| e | (a ^ b));
    ecart == 0 && *pid == pid_attendu
}

/// A new one-time number: 16 random bytes in hex.
#[cfg(windows)]
fn nouveau_numero() -> String {
    use hbb_common::rand::{rngs::OsRng, RngCore};
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(windows)]
pub(crate) mod service {
    use super::*;
    use crate::ipc::ConnectionTmpl;
    use parity_tokio_ipc::ConnectionClient as ConnClient;
    use hbb_common::{anyhow::anyhow, bail, sleep, ResultType};
    use std::sync::Mutex;
    use winapi::{
        shared::minwindef::{DWORD, TRUE},
        um::{
            handleapi::CloseHandle,
            minwinbase::STILL_ACTIVE,
            processthreadsapi::{GetExitCodeProcess, GetProcessId},
            winnt::HANDLE,
        },
    };

    /// The `--cm` this service started last: its process handle (kept open), pid, number and session.
    struct Lance {
        process: usize,
        pid: u32,
        nonce: String,
        session: u32,
    }

    impl Lance {
        fn vivant(&self) -> bool {
            let mut code: DWORD = 0;
            unsafe { GetExitCodeProcess(self.process as HANDLE, &mut code) == TRUE && code == STILL_ACTIVE }
        }
    }

    impl Drop for Lance {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.process as HANDLE) };
        }
    }

    static LANCE: Mutex<Option<Lance>> = Mutex::new(None);

    /// R20: the session this `--server` runs in, only if it is the active one.
    pub(crate) fn session_active() -> Option<u32> {
        let mienne = crate::platform::get_current_process_session_id()?;
        let active = crate::platform::get_current_session_id(crate::platform::is_share_rdp());
        (active != u32::MAX && mienne == active).then_some(mienne)
    }

    /// The number and pid of our `--cm`, if it still runs in this session.
    fn actuel(session: u32) -> Option<(String, u32)> {
        let mut l = LANCE.lock().unwrap();
        match l.as_ref() {
            Some(c) if c.session == session && c.vivant() => Some((c.nonce.clone(), c.pid)),
            Some(_) => {
                *l = None;
                None
            }
            None => None,
        }
    }

    /// Starts `--cm --informatech-cm <number>` in `session` and keeps its handle. The previous one's handle is closed.
    fn lancer(session: u32) -> ResultType<(String, u32)> {
        let nonce = nouveau_numero();
        let exe = std::env::current_exe()?;
        let exe = exe.to_str().ok_or_else(|| anyhow!("exe path not in UTF-8"))?;
        let h = crate::platform::run_exe_in_session_process(exe, vec!["--cm", ARG, &nonce], session)?;
        let pid = unsafe { GetProcessId(h) };
        if pid == 0 {
            unsafe { CloseHandle(h) };
            bail!("informatech: no pid for the connection manager it started");
        }
        *LANCE.lock().unwrap() = Some(Lance {
            process: h as usize,
            pid,
            nonce: nonce.clone(),
            session,
        });
        Ok((nonce, pid))
    }

    /// One pipe to `_cm`, kept only if the `--cm` behind it is ours: number, pid, still running, session, exe.
    async fn joindre(nonce: &str, pid: u32, session: u32) -> ResultType<ConnectionTmpl<ConnClient>> {
        let mut s = crate::ipc::connect(1000, "_cm").await?;
        let premier = s
            .next_timeout(PREMIER_MESSAGE_MS)
            .await?
            .ok_or_else(|| anyhow!("informatech: the connection manager said nothing"))?;
        if !presentation_valide(&premier, nonce, pid) {
            bail!("informatech: a connection manager the service did not start");
        }
        if actuel(session).map(|(_, p)| p) != Some(pid) {
            bail!("informatech: the connection manager it started is gone");
        }
        if crate::platform::get_session_id_of_process(pid) != Some(session) {
            bail!("informatech: the connection manager is not in the active session");
        }
        crate::ipc::ensure_peer_executable_matches_current_by_pid_opt(Some(pid), "_cm")?;
        Ok(s)
    }

    /// R6, R20: the checked pipe to the `--cm` of the active session, started by this service. An error = no window.
    pub(crate) async fn ouvrir() -> ResultType<ConnectionTmpl<ConnClient>> {
        let session = session_active().ok_or_else(|| anyhow!("informatech: not the active Windows session"))?;
        // Ours still runs (it stays about 6 s after its last client): join it, checked like a new one.
        if let Some((nonce, pid)) = actuel(session) {
            match joindre(&nonce, pid, session).await {
                Ok(s) => return Ok(s),
                Err(e) => hbb_common::log::warn!("{e}"),
            }
        }
        let (nonce, pid) = lancer(session)?;
        let mut derniere = anyhow!("informatech: the connection manager did not answer");
        for _ in 0..20 {
            sleep(0.3).await;
            if actuel(session).is_none() {
                // It quit: another `--cm` holds the pipe, or it failed to start.
                bail!("informatech: the connection manager it started quit");
            }
            match joindre(&nonce, pid, session).await {
                Ok(s) => return Ok(s),
                Err(e) => derniere = e,
            }
        }
        Err(derniere)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    const N: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn r6_the_number_is_read_only_in_its_place_and_shape() {
        assert_eq!(numero_dans(&args(&["x.exe", "--cm", ARG, N])), Some(N.to_owned()));
        assert_eq!(numero_dans(&args(&["x.exe", "--cm"])), None, "upstream --cm: no number");
        assert_eq!(numero_dans(&args(&["x.exe", "--cm", ARG])), None, "nothing after it");
        assert_eq!(numero_dans(&args(&["x.exe", "--cm", ARG, &N[1..]])), None, "too short");
        assert_eq!(numero_dans(&args(&["x.exe", "--cm", ARG, &N.to_uppercase()])), None, "not lowercase hex");
        assert_eq!(numero_dans(&args(&["x.exe", "--cm", ARG, &format!("{N} ")])), None, "trailing space");
    }

    #[test]
    fn r6_test4_another_program_on_the_pipe_is_ignored() {
        let bon = Data::InformatechCm { nonce: N.to_owned(), pid: 42 };
        assert!(presentation_valide(&bon, N, 42));
        // Wrong number, wrong pid, empty expectations, or any other first message: not ours.
        let autre = Data::InformatechCm { nonce: N.replace('0', "1"), pid: 42 };
        assert!(!presentation_valide(&autre, N, 42));
        assert!(!presentation_valide(&bon, N, 43));
        assert!(!presentation_valide(&bon, "", 42));
        assert!(!presentation_valide(&Data::InformatechCm { nonce: String::new(), pid: 42 }, "", 42));
        assert!(!presentation_valide(&bon, N, 0));
        assert!(!presentation_valide(&Data::Authorize, N, 42));
        assert!(!presentation_valide(&Data::InformatechCm { nonce: format!("{N}0"), pid: 42 }, N, 42));
    }
}

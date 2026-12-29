use crate::common::*;
use windows::{core::*, Win32::{Foundation::*, Security::{*, Authorization::*}, Storage::FileSystem::*, System::{Com::CoCreateGuid, Threading::*, Pipes::*}}};
use std::{os::windows::io::FromRawHandle, fs::File, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}}, thread::{self, JoinHandle}, time::{Instant, Duration}};

pub struct Output {
    pub seq: u64, pub live: Arc<Vec<u8>>, pub standby: Arc<Vec<u8>>, pub updated: Instant, pub frozen: bool, pub blank: bool
}

impl Output {
    pub fn pixels(&self) -> Arc<Vec<u8>> {
        if self.blank || self.seq == 0 || (!self.frozen && self.updated.elapsed()>Duration::from_secs(3)) {
            self.standby.clone()
        } else {
            self.live.clone()
        }
    }
}

pub struct Shared {
    pub output: Mutex<Output>, pub count: AtomicUsize, pub starts: AtomicUsize, active: AtomicBool
}

pub struct Server {
    pub name: String, pub shared: Arc<Shared>, worker: Option<JoinHandle<()>>
}

fn sid() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = File::from_raw_handle(token.0);
        use std::os::windows::io::AsRawHandle;
        let h = HANDLE(token.as_raw_handle());
        let mut n = 0;
        let _ = GetTokenInformation(h, TokenUser, None, 0, &mut n);
        check(n >= std::mem::size_of::<TOKEN_USER>() as u32)?;
        let mut v = vec![0usize;(n as usize).div_ceil(std::mem::size_of::<usize>())];
        GetTokenInformation(h, TokenUser, Some(v.as_mut_ptr().cast()), n, &mut n)?;
        let user = &*v.as_ptr().cast::<TOKEN_USER>();
        let mut p = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut p)?;
        let id = p.to_string();
        let _ = LocalFree(Some(HLOCAL(p.0.cast())));
        Ok(id?)
    }
}

fn listen(name: &str, user: &str, first: bool) -> Result<Pipe> {
    unsafe {
        let acl = HSTRING::from(format!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;{user})"));
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&acl, SDDL_REVISION_1, &mut sd, None)?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as _, lpSecurityDescriptor: sd.0, bInheritHandle: BOOL(0)
        };
        let mut mode = PIPE_ACCESS_DUPLEX|FILE_FLAG_OVERLAPPED;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE
        }
        let h = CreateNamedPipeW(&HSTRING::from(name), mode, PIPE_TYPE_BYTE|PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES,
        65536, 4096, 1000, Some(&sa));
        let e = Error::from_thread();
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        if h.is_invalid() {
            return Err(e)
        }
        Ok(Pipe(File::from_raw_handle(h.0)))
    }
}

fn client(p: Pipe, s: Arc<Shared>) {
    let mut held = false;
    while s.active.load(SeqCst) {
        let mut req = [0];
        if p.read(&mut req, 5000).is_err() || !matches!(req[0], 1|2) {
            break
        }
        if !held {
            s.count.fetch_add(1, SeqCst);
            held = true;
        }
        if req[0] == 2 {
            s.starts.fetch_add(1, SeqCst);
            if p.write(&req).is_err() {
                break
            }
            continue
        }
        let (seq, frame) = {
            let out = s.output.lock().unwrap();
            (out.seq, out.pixels())
        };
        let mut header = [0;16];
        header[..4].copy_from_slice(&MAGIC.to_le_bytes());
        header[4..8].copy_from_slice(&(frame.len() as u32).to_le_bytes());
        header[8..].copy_from_slice(&seq.to_le_bytes());
        if p.write(&header).and_then(|_|p.write(&frame)).is_err() {
            break
        }
    }
    if held {
        s.count.fetch_sub(1, SeqCst);
    }
}

impl Server {
    pub fn new(m: Mode, standby: Arc<Vec<u8>>, persistent: bool) -> Result<Self> {
        let user = sid()?;
        let name = if persistent {
            format!("{PREFIX}Available-{user}")
        } else {
            format!("{PREFIX}{{{:?}}}", unsafe {
                CoCreateGuid()?
            })
        };
        let mut pipe = listen(&name, &user, true)?;
        let shared = Arc::new(Shared {
            output: Mutex::new(Output {
                seq: 0, live: Arc::new(m.black()), standby, updated: Instant::now(), frozen: false, blank: true
            }), count: AtomicUsize::new(0), starts: AtomicUsize::new(0), active: AtomicBool::new(true)
        });
        let s = shared.clone();
        let endpoint = name.clone();
        let worker = thread::spawn(move || {
            let mut clients: Vec<JoinHandle<()> >= vec![];
            while s.active.load(SeqCst) {
                match pipe.accept() {
                    Ok(()) => {
                        let next = match listen(&endpoint, &user, false) {
                            Ok(p) => p, Err(_) => break
                        };
                        let old = std::mem::replace(&mut pipe, next);
                        let state = s.clone();
                        clients.retain(|h|!h.is_finished());
                        clients.push(thread::spawn(move || client(old, state)));
                    }
                    Err(e)if e.code() == ERROR_TIMEOUT.to_hresult() => continue,
                    Err(_) => break,
                }
            }
            for c in clients {
                let _ = c.join();
            }
        });
        Ok(Self {
            name, shared, worker: Some(worker)
        })
    }
    pub fn count(&self) -> usize {
        self.shared.count.load(SeqCst)
    }
    pub fn starts(&self) -> usize {
        self.shared.starts.load(SeqCst)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.active.store(false, SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

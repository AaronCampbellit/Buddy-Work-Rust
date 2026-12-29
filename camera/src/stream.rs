use super::*;
use std::{collections::VecDeque, sync::Condvar, thread::{self, JoinHandle}, time::Duration};
#[implement(IMFMediaStream2)]
pub(super) struct Stream {
    pub(super) events: IMFMediaEventQueue, pub(super) desc: IMFStreamDescriptor, pub(super) core: Arc<Core>, pub(super) _lease: Lease
}

struct State {
    owner: Option<IMFMediaSource>, queue: VecDeque<Option<IUnknown>>, alloc: Option<IMFVideoSampleAllocatorEx>,
    initialized: bool,
    status: MF_STREAM_STATE, epoch: i64, tick: u64, pipe: Option<Pipe>, worker: Option<JoinHandle<()>>
}

pub(super) struct Core {
    m: Mode, name: String, demand: bool, events: IMFMediaEventQueue, state: Mutex<State>, wake: Condvar
}

// Media Foundation's MTA event queues and sample allocators are free threaded.
// Access to the allocator, source and sample tokens is serialized by state.
unsafe impl Send for Core {
}

unsafe impl Sync for Core {
}

impl Core {
    pub fn new(m: Mode, name: String, demand: bool, events: IMFMediaEventQueue) -> Arc<Self> {
        Arc::new(Self {
            m, name, demand, events, state: Mutex::new(State {
                owner: None, queue: VecDeque::new(), alloc: None, initialized: false, status: MF_STREAM_STATE_STOPPED, epoch: 0,
                tick: 0, pipe: None, worker: None
            }), wake: Condvar::new()
        })
    }
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        let s = self.state.lock().unwrap();
        if s.owner.is_none() {
            return Err(MF_E_SHUTDOWN.into())
        }
        Ok(s)
    }
    pub fn attach(self: &Arc<Self>, owner: IMFMediaSource) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        let core = self.clone();
        let worker = thread::Builder::new().spawn(move || core.run()).map_err(|_|E_OUTOFMEMORY)?;
        s.owner = Some(owner);
        s.worker = Some(worker);
        Ok(())
    }
    pub fn close(&self) {
        let join = {
            let mut s = self.state.lock().unwrap();
            s.queue.clear();
            s.pipe.take();
            s.alloc.take();
            s.owner.take();
            self.wake.notify_all();
            s.worker.take()
        };
        if let Some(j) = join {
            let _ = j.join();
        }
        unsafe {
            let _ = self.events.Shutdown();
        }
    }
    pub fn allocator(&self, a: IMFVideoSampleAllocatorEx) -> Result<()> {
        let mut s = self.lock()?;
        if s.status == MF_STREAM_STATE_RUNNING {
            return Err(MF_E_INVALIDREQUEST.into())
        }
        s.alloc = Some(a);
        s.initialized = false;
        Ok(())
    }
    pub fn prepare(&self, ty: &IMFMediaType) -> Result<()> {
        unsafe {
            let mut s = self.lock()?;
            if !Mode::read(ty)?.same(self.m) || ty.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
                return Err(MF_E_INVALIDMEDIATYPE.into())
            }
            if s.alloc.is_none() {
                let mut raw = null_mut();
                MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)?;
                s.alloc = Some(IMFVideoSampleAllocatorEx::from_raw(raw));
            }
            if s.status != MF_STREAM_STATE_RUNNING {
                s.alloc.as_ref().unwrap().InitializeSampleAllocator(10, ty)?;
                s.initialized = true
            }
            Ok(())
        }
    }
    pub fn start(&self) -> Result<()> {
        let mut s = self.lock()?;
        if !s.initialized {
            return Err(MF_E_INVALID_STATE_TRANSITION.into())
        }
        if s.status != MF_STREAM_STATE_RUNNING {
            s.epoch = unsafe {
                MFGetSystemTime()
            };
            s.tick = 0;
            s.status = MF_STREAM_STATE_RUNNING;
            if self.demand {
                s.pipe = self.connect().ok();
            }
            self.wake.notify_one();
        }
        signal(&self.events, MEStreamStarted)
    }
    fn connect(&self) -> Result<Pipe> {
        let p = Pipe::open(&self.name)?;
        if self.demand {
            p.write(&[2])?;
            let mut a = [0];
            p.read(&mut a, 1000)?;
            check(a == [2])?
        }
        Ok(p)
    }
    pub fn stop(&self, pause: bool) -> Result<()> {
        let mut s = self.lock()?;
        if pause && s.status == MF_STREAM_STATE_STOPPED {
            return Err(MF_E_INVALID_STATE_TRANSITION.into())
        }
        s.status = if pause {
            MF_STREAM_STATE_PAUSED
        } else {
            MF_STREAM_STATE_STOPPED
        };
        s.queue.clear();
        s.pipe = None;
        self.wake.notify_all();
        if pause {
            Ok(())
        } else {
            signal(&self.events, MEStreamStopped)
        }
    }
    fn frame(&self, s: &mut State, pixels: &mut [u8]) -> Result<()> {
        if s.pipe.is_none() {
            s.pipe = Some(self.connect()?)
        }
        let p = s.pipe.as_ref().unwrap();
        p.write(&[1])?;
        let mut header = [0;16];
        p.read(&mut header, 1000)?;
        check(header[..4] == MAGIC.to_le_bytes() && header[4..8] == (pixels.len() as u32).to_le_bytes())?;
        p.read(pixels, 1000)
    }
    fn fill(&self, s: &mut State, pixels: &mut [u8], due: i64) -> Result<IMFSample> {
        unsafe {
            let sample = s.alloc.as_ref().ok_or(MF_E_INVALIDREQUEST)?.AllocateSample()?;
            if self.frame(s, pixels).is_err() {
                s.pipe = None;
                pixels[..self.m.w*self.m.h].fill(if self.m.full {
                    0
                } else {
                    16
                });
                pixels[self.m.w*self.m.h..].fill(128);
            }
            let b = sample.GetBufferByIndex(0)?;
            if let Ok(two) = b.cast::<IMF2DBuffer>() {
                two.ContiguousCopyFrom(pixels)?
            } else {
                let mut ptr = null_mut();
                let mut max = 0;
                b.Lock(&mut ptr, Some(&mut max), None)?;
                if (max as usize)<pixels.len() {
                    b.Unlock()?;
                    return Err(MF_E_BUFFERTOOSMALL.into())
                }
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), ptr, pixels.len());
                b.Unlock()?;
            }
            b.SetCurrentLength(pixels.len() as u32)?;
            sample.SetSampleTime(due)?;
            sample.SetSampleDuration(self.m.time(s.tick+1)-self.m.time(s.tick))?;
            if let Some(Some(t)) = s.queue.front() {
                sample.SetUnknown(&MFSampleExtension_Token, t)?
            }
            sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            Ok(sample)
        }
    }
    fn run(&self) {
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return
            }
            let mut pixels = self.m.black();
            let mut s = self.state.lock().unwrap();
            while s.owner.is_some() {
                if s.queue.is_empty() || s.status != MF_STREAM_STATE_RUNNING {
                    s = self.wake.wait(s).unwrap();
                    continue
                }
                let now = MFGetSystemTime();
                let mut due = s.epoch+self.m.time(s.tick);
                if due>now {
                    s = self.wake.wait_timeout(s, Duration::from_nanos((due-now).min(10_000_000) as u64*100)).unwrap().0;
                    continue
                }
                if now-due>2*self.m.time(1) {
                    due = now;
                    s.tick = 0;
                    s.epoch = now;
                }
                let sample = self.fill(&mut s, &mut pixels, due);
                if matches!(&sample, Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY) {
                    s = self.wake.wait_timeout(s, Duration::from_millis(2)).unwrap().0;
                    continue
                }
                s.queue.pop_front();
                s.tick += 1;
                let _ = match sample {
                    Ok(f) => self.events.QueueEventParamUnk(MEMediaSample.0 as _, &GUID::zeroed(), S_OK, &f), Err(e) => self.events.QueueEventParamVar(MEError.0 as _,
                    &GUID::zeroed(), e.code(), null())
                };
            }
            drop(s);
            CoUninitialize()
        }
    }
}

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.core.lock()?.owner.clone().ok_or(MF_E_SHUTDOWN.into())
    }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        Ok(self.desc.clone())
    }
    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        let mut s = self.core.lock()?;
        if s.status != MF_STREAM_STATE_RUNNING {
            return Err(MF_E_INVALIDREQUEST.into())
        }
        if s.queue.len() >= 8 {
            return Err(MF_E_NOTACCEPTING.into())
        }
        s.queue.push_back(token.as_ref().cloned());
        self.core.wake.notify_one();
        Ok(())
    }
}

impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, v: MF_STREAM_STATE) -> Result<()> {
        match v {
            MF_STREAM_STATE_RUNNING => self.core.start(), MF_STREAM_STATE_STOPPED => self.core.stop(false), MF_STREAM_STATE_PAUSED => self.core.stop(true),
            _ => Err(MF_E_INVALID_STATE_TRANSITION.into())
        }
    }
    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        Ok(self.core.lock()?.status)
    }
}

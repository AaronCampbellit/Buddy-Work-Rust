use crate::{common::*, drawing::*, transport::*, input::*, scene::*, pixels::*};
use windows::{core::*, Win32::Foundation::*};
use std::{sync::Arc, time::{Instant, Duration}, rc::Rc, cell::RefCell};
use serde_json::{json, Value};

type Feed = Rc<RefCell<Input>>;
pub struct Host {
    pub m: Mode, pub server: Server, sel: Selection, pub demand: bool, green: bool,
    enabled: bool, standby: bool, preview: bool, capturing: bool, starts: u64, error: String, scene: Scene,
    primary: Option<Feed>, secondary: Option<Feed>, draft: Option<(String, Scene, Option<Feed>)>,
    raw: Vec<u8>, next: Instant, retry: Instant, frame_no: u64
}

fn fixture(m: Mode, n: u64, green: bool) -> Vec<u8> {
    let mut f = m.black();
    if green {
        let red = yuv([200+(n%50) as u8, 0, 0], m);
        let bg = yuv([0, 255, 0], m);
        for y in (0..m.h).step_by(2) {
            for x in (0..m.w).step_by(2) {
                let c = if x>m.w/3 && x<m.w*2/3 && y>m.h/3 && y<m.h*2/3 {
                    red
                } else {
                    bg
                };
                let p = y*m.w+x;
                for i in [p, p+1, p+m.w, p+m.w+1] {
                    f[i] = c[0].round() as u8
                }
                let u = (m.h+y/2)*m.w+x;
                f[u] = c[1].round() as u8;
                f[u+1] = c[2].round() as u8;
            }
        }
    } else {
        for y in 0..m.h {
            for x in 0..m.w {
                f[y*m.w+x] = 16+((x/32+y/32+n as usize)%200) as u8
            }
        }
    }
    f
}

fn compose(scene: &mut Scene, frame: &mut Vec<u8>, m: Mode, feed: &Option<Feed>) -> Result<()> {
    let mut input = feed.as_ref().map(|i|i.borrow_mut());
    scene.compose(frame, m, input.as_deref_mut())
}

impl Host {
    pub fn new(sel: Selection, mode: Option<Mode>, config: &str, green: bool, demand: bool, persistent: bool, enabled: bool) -> Result<Self> {
        let primary = if mode.is_none() {
            Some(Rc::new(RefCell::new(Input::new(sel.clone(), None)?)))
        } else {
            None
        };
        let m = mode.unwrap_or_else( || primary.as_ref().unwrap().borrow().m);
        let scene = Scene::new(m, Config::read(config)?)?;
        let server = Server::new(m, scene.standby.clone(), persistent)?;
        let mut h = Self {
            m, server, sel, demand, green, enabled, standby: false, preview: false, capturing: false, starts: 0, error: String::new(),
            scene, primary, secondary: None, draft: None, raw: m.black(), next: Instant::now(), retry: Instant::now(), frame_no: 0
        };
        if !demand {
            h.start_inputs()?;
        }
        Ok(h)
    }
    fn wanted(&self) -> bool {
        self.enabled && (!self.demand || (!self.standby && (self.server.count()>0 || self.preview)))
    }
    fn open(&self, sel: &Selection) -> Result<Feed> {
        for feed in [self.primary.as_ref(), self.secondary.as_ref(), self.draft.as_ref().and_then(|d|d.2.as_ref())].into_iter().flatten() {
            let current = feed.borrow();
            if sel.id == current.sel.id && sel.screen == current.sel.screen {
                if *sel != current.sel {
                    return fail("Stop output before changing the active camera format")
                }
                drop(current);
                feed.borrow_mut().frame()?;
                return Ok(feed.clone())
            }
        }
        Ok(Rc::new(RefCell::new(Input::new(sel.clone(), Some(self.m))?)))
    }
    fn feeds(&self, sel: &Selection, scene: &Scene) -> Result<(Option<Feed>, Option<Feed>)> {
        if scene.cfg.pip.as_ref().is_some_and(|s|s.id == sel.id && !s.screen) {
            return fail("Choose a different second camera")
        }
        if !self.wanted() {
            return Ok((None, None))
        }
        let a = if sel.id.is_empty() {
            None
        } else {
            Some(self.open(sel)?)
        };
        let b = scene.cfg.pip.as_ref().map(|s|self.open(s)).transpose()?;
        Ok((a, b))
    }
    fn start_inputs(&mut self) -> Result<()> {
        (self.primary, self.secondary) = self.feeds(&self.sel, &self.scene)?;
        self.capturing = true;
        self.starts += 1;
        self.next = Instant::now();
        self.error.clear();
        Ok(())
    }
    fn stop_inputs(&mut self) {
        self.capturing = false;
        self.primary = None;
        self.secondary = None;
        self.draft = None;
        self.error.clear();
        self.retry = Instant::now();
        self.raw = self.m.black();
        let mut o = self.server.shared.output.lock().unwrap();
        o.seq = 0;
        o.blank = true;
        o.frozen = false;
        o.live = Arc::new(self.m.black());
    }
    fn switch(&mut self, sel: Selection, file: Option<&str>) -> Result<()> {
        check(sel.index >= -1)?;
        let candidate = file.filter(|s|!s.is_empty()).map(|s|Scene::new(self.m, Config::read(s)?)).transpose()?;
        let (a, b) = self.feeds(&sel, candidate.as_ref().unwrap_or(&self.scene))?;
        self.primary = a;
        self.secondary = b;
        self.sel = sel;
        if let Some(scene) = candidate {
            self.scene = scene;
        }
        self.draft = None;
        self.error.clear();
        self.next = Instant::now();
        self.retry = self.next;
        let mut o = self.server.shared.output.lock().unwrap();
        o.standby = self.scene.standby.clone();
        if !o.frozen {
            o.blank = true;
            o.seq = 0;
        }
        Ok(())
    }
    fn capture(&mut self) -> Result<()> {
        let m = self.m;
        let raw = if let Some(a) = &self.primary {
            let mut i = a.borrow_mut();
            let sm = i.m;
            let f = i.frame()?;
            if m.w == sm.w && m.h == sm.h {
                f.to_vec()
            } else {
                let mut dest = m.black();
                fit(f, sm, &mut dest, m, (0, 0, m.w, m.h));
                dest
            }
        } else {
            fixture(m, self.frame_no, self.green)
        };
        let mut frame = raw.clone();
        compose(&mut self.scene, &mut frame, m, &self.secondary)?;
        self.frame_no += 1;
        self.error.clear();
        let mut o = self.server.shared.output.lock().unwrap();
        if !o.frozen {
            o.live = Arc::new(frame);
            self.raw = raw;
        }
        o.updated = Instant::now();
        o.seq += 1;
        o.blank = self.standby || !self.enabled;
        Ok(())
    }
    pub fn tick(&mut self) -> Duration {
        let poll = Duration::from_millis(15);
        let now = Instant::now();
        if !self.wanted() {
            if self.capturing {
                self.stop_inputs()
            }
            return poll
        }
        if now<self.retry {
            return poll
        }
        let r = ( || {
            if !self.capturing {
                self.start_inputs()?
            }
            if now >= self.next {
                self.capture()?;
                self.next = (self.next+Duration::from_nanos(self.m.time(1) as u64*100)).max(Instant::now());
            }
            Ok::<_, Error>(())
        })();
        if let Err(e) = r {
            if self.demand {
                self.stop_inputs()
            }
            self.error = e.message();
            self.retry = Instant::now()+Duration::from_secs(1);
            let mut o = self.server.shared.output.lock().unwrap();
            o.blank = true;
            o.frozen = false;
            return poll;
        }
        self.next.saturating_duration_since(Instant::now()).min(poll)
    }
    pub fn status(&self) -> Value {
        let o = self.server.shared.output.lock().unwrap();
        let state = if !self.enabled {
            "disabled"
        } else if self.demand && self.server.count() == 0 && !self.preview {
            "idle"
        } else if self.standby {
            "standby"
        } else if !self.error.is_empty() {
            "error"
        } else if o.frozen {
            "frozen"
        } else if o.seq == 0 {
            "starting"
        } else if o.updated.elapsed()>Duration::from_secs(3) {
            "standby"
        } else {
            "live"
        };
        json!({
            "ok": true, "state": state, "mode": mode_json(self.m), "deviceId": self.sel.id, "modeIndex": self.sel.index, "frames": o.seq, "available": self.demand,
            "cameraEnabled": self.enabled, "consumers": self.server.count(), "streamStarts": self.server.starts(), "previewActive": self.preview, "standbySelected": self.standby,
            "capturing": self.capturing, "captureStarts": self.starts, "message": self.error
        })
    }
    pub fn draft(&mut self, file: &str, standby: bool, offline: bool) -> Result<Value> {
        let text = std::fs::read_to_string(file).map_err(|_|Error::new(E_FAIL, "Missing draft settings"))?;
        let key = format!("{}|{standby}|{}", text, self.enabled);
        if self.draft.as_ref().is_none_or(|d|d.0 != key) {
            let scene = Scene::new(self.m, Config::parse(&text)?)?;
            let input = if self.enabled && !standby {
                scene.cfg.pip.as_ref().map(|s| {
                    if !s.screen && s.id == self.sel.id {
                        return fail("Choose a different second camera")
                    }
                    self.open(s)
                }).transpose()?
            } else {
                None
            };
            self.draft = Some((key, scene, input));
        }
        if self.demand {
            self.preview = !standby;
        }
        let (_, scene, input) = self.draft.as_mut().unwrap();
        let mut f = if offline || !self.enabled {
            self.m.black()
        } else {
            self.raw.clone()
        };
        if standby {
            f = (*scene.standby).clone()
        } else {
            compose(scene, &mut f, self.m, input)?;
        }
        Ok(json!({
            "ok": true, "preview": preview(&f, self.m)
        }))
    }
    pub fn command(&mut self, line: &str) -> Result<Value> {
        let args = tokens(line)?;
        let a: Vec<_ >= args.iter().map(String::as_str).collect();
        match a.as_slice() {
            ["status"] => {
            },
            ["camera-off"] => {
                self.enabled = false;
                self.preview = false;
                self.draft = None;
                self.standby = false;
                self.stop_inputs();
            },
            ["camera-on"] => {
                self.enabled = true;
                self.retry = Instant::now();
            },
            ["standby"] => {
                self.standby = true;
                self.preview = false;
                self.draft = None;
                let mut o = self.server.shared.output.lock().unwrap();
                o.frozen = false;
                o.blank = true;
            },
            ["resume"] => {
                self.standby = false;
                self.server.shared.output.lock().unwrap().frozen = false;
                self.next = Instant::now();
            },
            ["freeze"] => {
                let mut o = self.server.shared.output.lock().unwrap();
                if o.blank || o.seq == 0 || o.updated.elapsed()>Duration::from_secs(3) {
                    return fail("No live frame is available to freeze")
                }
                o.frozen = true;
            },
            ["effects", file] => {
                check(!file.is_empty())?;
                self.switch(self.sel.clone(), Some(file))?;
            },
            ["switch", id, index, rest @ ..] if rest.len() <= 1 => {
                check(!id.is_empty())?;
                self.switch(Selection {
                    id: id.to_string(), index: number(index)?, screen: false
                },
                rest.first().copied())?;
            },
            ["preview"] => {
                self.preview = self.demand;
                let frame = self.server.shared.output.lock().unwrap().pixels();
                return Ok(json!({
                    "ok": true, "preview": preview(&frame, self.m)
                }))
            },
            ["preview-camera"] => {
                let o = self.server.shared.output.lock().unwrap();
                if o.blank || o.seq == 0 || o.updated.elapsed()>Duration::from_secs(3) {
                    return fail("Show live camera preview before sampling")
                }
                drop(o);
                return Ok(json!({
                    "ok": true, "preview": preview(&self.raw, self.m)
                }))
            },
            ["preview-clear"] => {
                self.preview = false;
                self.draft = None;
                return Ok(json!({
                    "ok": true
                }))
            },
            ["preview-draft", file, s] => return self.draft(file, *s != "0", false),
            _ => return fail("Unknown camera command")
        }
        if !self.wanted() && self.capturing {
            self.stop_inputs()
        }
        Ok(self.status())
    }
}

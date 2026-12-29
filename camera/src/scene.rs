use crate::{common::*, pixels::*, onnx::Model, input::{Selection, Input}, drawing::*};
use windows::{core::*, Win32::Foundation::*};
use std::{sync::Arc, time::Instant};

pub fn tokens(line: &str) -> Result<Vec<String>> {
    let mut chars = line.chars().peekable();
    let mut v = vec![];
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue
        }
        let mut word = String::new();
        if c == '"' {
            loop {
                match chars.next().ok_or(E_INVALIDARG)? {
                    '"' => break, '\\' => word.push(chars.next().ok_or(E_INVALIDARG)?), x => word.push(x)
                }
            }
        }
        else {
            word.push(c);
            while chars.peek().is_some_and(|x|!x.is_whitespace()) {
                word.push(chars.next().unwrap())
            }
        }
        v.push(word)
    }
    Ok(v)
}

pub fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    s.parse().map_err(|_|E_INVALIDARG.into())
}
#[derive(Default)]
pub struct Config {
    enabled: bool, tolerance: u32, soft: u32, spill: u32, key: u32, bfit: bool, sfit: bool, color: u32, text: u32, bg: String,
    standby: String, title: String,
    name_on: bool, name_corner: usize, name_color: u32, name_bg: u32, name: String, logo_on: bool, logo_corner: usize,
    logo_size: usize, logo: String,
    pub pip: Option<Selection>, pip_corner: usize, pip_size: usize, layout: bool, mirror: bool, output: bool, mode: usize,
}

impl Config {
    pub fn parse(s: &str) -> Result<Self> {
        let mut fields = tokens(s)?.into_iter();
        macro_rules! next {
            () => {
                fields.next().ok_or(E_INVALIDARG)?
            }
        }
        macro_rules! num {
            () => {
                number(&next!())?
            }
        }
        macro_rules! flag {
            () => {
                match next!().as_str() {
                    "0" => false, "1" => true, _ => return fail("Invalid scene flag")
                }
            }
        }
        let version: u32 = num!();
        check((1..=4).contains(&version))?;
        let mut c = Self {
            enabled: flag!(), tolerance: num!(), soft: num!(), spill: num!(), key: num!(), bfit: flag!(), sfit: flag!(), color: num!(),
            text: num!(), bg: next!(), standby: next!(), title: next!(), ..Default::default()
        };
        if version >= 2 {
            c.name_on = flag!();
            c.name_corner = num!();
            c.name_color = num!();
            c.name_bg = num!();
            c.name = next!();
            c.logo_on = flag!();
            c.logo_corner = num!();
            c.logo_size = num!();
            c.logo = next!();
            let enabled = flag!();
            let screen = flag!();
            let index = num!();
            c.pip_corner = num!();
            c.pip_size = num!();
            c.layout = flag!();
            let id = next!();
            check(c.name_corner <= 3 && c.logo_corner <= 3 && c.pip_corner <= 3 && c.name_color <= 0xffffff && c.name_bg <= 0xffffff && c.name.len() <= 480 && c.logo.len() <= 32768 && id.len() <= 16384 && index >= -1 && (!c.logo_on || !c.logo.is_empty()) && (5..=40).contains(&c.logo_size) && (15..=50).contains(&c.pip_size))?;
            if enabled {
                check(!id.is_empty())?;
                c.pip = Some(Selection {
                    id, index, screen
                });
            }
        }
        if version >= 3 {
            c.mirror = flag!();
            c.output = flag!()
        }
        if version == 4 {
            c.mode = num!()
        }
        check(fields.next().is_none() && c.mode <= 2 && c.tolerance <= 100 && c.soft>0 && c.soft <= 100 && c.spill <= 100 && c.key <= 0xffffff && c.color <= 0xffffff && c.text <= 0xffffff && c.bg.len() <= 32768 && c.standby.len() <= 32768 && c.title.len() <= 480 && (!c.enabled || c.mode == 1 || !c.bg.is_empty()))?;
        Ok(c)
    }
    pub fn read(file: &str) -> Result<Self> {
        if file.is_empty() {
            return Ok(Self {
                color: 0x18232e, text: 0xffffff, title: "Be right back".into(), ..Default::default()
            })
        }
        let text = std::fs::read_to_string(file).map_err(|_|Error::new(E_FAIL, "Cannot read camera settings"))?;
        Self::parse(&text)
    }
}

struct Layer {
    pixels: Vec<u8>, alpha: Vec<u8>, m: Mode, corner: usize
}

impl Layer {
    fn blend(&self, f: &mut [u8], m: Mode) {
        let (ox, oy, w, h) = corner(m, self.m.w, self.m.h, self.corner);
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let mut sum = 0;
                for j in y..y+2 {
                    for i in x..x+2 {
                        let s = j*self.m.w+i;
                        let d = (oy+j)*m.w+ox+i;
                        let a = self.alpha.get(s).copied().unwrap_or(255) as u32;
                        sum += a;
                        f[d] = mix(self.pixels[s], f[d], a);
                    }
                }
                for i in 0..2 {
                    let s = (self.m.h+y/2)*self.m.w+x+i;
                    let d = (m.h+(oy+y)/2)*m.w+ox+x+i;
                    f[d] = mix(self.pixels[s], f[d], sum/4)
                }
            }
        }
    }
}

pub struct Scene {
    pub cfg: Config, pub standby: Arc<Vec<u8>>, bg: Vec<u8>, table: Vec<u8>, layers: Vec<Layer>,
    model: Option<Model>, matte: Matte, clock: Instant
}

impl Scene {
    pub fn new(m: Mode, c: Config) -> Result<Self> {
        let (mut standby, _) = render(m, &c.standby, c.sfit, c.color, &c.title, c.text, false, false)?;
        if c.output {
            mirror(&mut standby, m)
        }
        let mut layers = vec![];
        if c.name_on && !c.name.is_empty() {
            let (lm, pixels) = plate(m, &c.name, c.name_bg, c.name_color)?;
            let alpha = vec![];
            layers.push(Layer {
                pixels, alpha, m: lm, corner: c.name_corner
            });
        }
        if c.logo_on {
            let dim = |n: usize|(n*c.logo_size/100&!1).max(2);
            let lm = Mode {
                w: dim(m.w), h: dim(m.h), ..m
            };
            let (pixels, alpha) = render(lm, &c.logo, true, 0, "", 0, true, false)?;
            layers.push(Layer {
                pixels, alpha, m: lm, corner: c.logo_corner
            });
        }
        let bg = if c.enabled && c.mode != 1 {
            render(m, &c.bg, c.bfit, 0, "", 0, false, false)?.0
        } else {
            vec![]
        };
        let table = if c.enabled && c.mode == 0 {
            lut(c.key, c.tolerance, c.soft, c.spill, m)
        } else {
            vec![]
        };
        let model = if c.enabled && c.mode>0 {
            Some(Model::new()?)
        } else {
            None
        };
        Ok(Self {
            cfg: c, standby: Arc::new(standby), bg, table, layers, model, matte: Matte::default(), clock: Instant::now()
        })
    }
    pub fn compose(&mut self, f: &mut Vec<u8>, m: Mode, secondary: Option<&mut Input>) -> Result<()> {
        let c = &self.cfg;
        if c.mirror {
            mirror(f, m)
        }
        if let Some(model) = &mut self.model {
            let (mut mask, guide) = model.mask(f, m)?;
            self.matte.refine(&mut mask, &guide, self.clock.elapsed().as_millis() as u64);
            background(f, m, &mask, &guide, (c.mode == 2).then_some(&self.bg));
        } else if c.enabled {
            key(f, m, &self.bg, &self.table);
        }
        if let Some(src) = secondary {
            let area = corner(m, m.w*c.pip_size/100, m.h*c.pip_size/100, c.pip_corner);
            let sm = src.m;
            let other = src.frame()?;
            if c.layout {
                let camera = std::mem::replace(f, m.black());
                fit(other, sm, f, m, (0, 0, m.w, m.h));
                clear(f, m, area);
                fit(&camera, m, f, m, area);
            }
            else {
                clear(f, m, area);
                fit(other, sm, f, m, area)
            }
        }
        for layer in &self.layers {
            layer.blend(f, m)
        }
        if c.output {
            mirror(f, m)
        }
        Ok(())
    }
}

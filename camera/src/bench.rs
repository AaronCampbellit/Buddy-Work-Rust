use crate::{common::*, pixels::*, onnx::Model};
use std::{path::Path, time::Instant, hint::black_box, io::Write};
use windows::{core::*, Win32::Foundation::*};

pub fn benchmark(root: &Path, out: &Path) -> Result<()> {
    let mut csv = std::fs::File::create(out).map_err(|_|E_FAIL)?;
    writeln!(csv, "height,task,pair,rust_ms,diff_bytes,max_difference").map_err(|_|E_FAIL)?;
    let mut model = Model::new()?;
    for (w, h) in [(1280, 720), (1920, 1080)] {
        let m = Mode::new(w, h, 30, 1)?;
        let read = |height: usize, name: &str|std::fs::read(root.join(format!("{height}-{name}.raw"))).map_err(|_|Error::new(E_FAIL,
        "Missing reference data"));
        let data = |name: &str|read(h, name);
        let floats = |name: &str| -> Result<Vec<f32>> {
            Ok(data(name)?.chunks_exact(4).map(|b|f32::from_le_bytes(b.try_into().unwrap())).collect())
        };
        let photo = data("photo")?;
        let back = data("back")?;
        let keyed = data("keyed")?;
        let lut = data("lut")?;
        let other = if h == 720 {
            Mode::new(1920, 1080, 30, 1)?
        } else {
            Mode::new(1280, 720, 30, 1)?
        };
        let second = read(other.h, "photo")?;
        let small = Mode::new(960, 540, 30, 1)?;
        let area = corner(m, w*30/100, h*30/100, 3);
        let guide = floats("guide")?;
        let mask = floats("mask")?;
        let tensor = floats("tensor")?;
        let mut input = vec![0.;3*N];
        let mut g = vec![0.;N];
        check(photo.len() == m.bytes() && back.len() == m.bytes() && keyed.len() == m.bytes() && lut.len() == 65536*3 && second.len() == other.bytes() && mask.len() == N && guide.len() == N)?;
        for name in ["mirror", "pip30", "resize540", "green", "scene", "prepare", "replace_pixels", "replace_ai", "blur_pixels", "blur_ai"] {
            let reference = data(name)?;
            let mut history = Matte::default();
            let mut output = vec![0;reference.len()];
            for n in 0..42 {
                if name == "resize540" {
                    output.fill(0)
                } else {
                    output.copy_from_slice(match name {
                        "pip30"|"scene" => &back, "green" => &keyed, _ => &photo
                    });
                }
                let frame = black_box(&mut output[..]);
                let start = Instant::now();
                match name {
                    "mirror" => mirror(frame, m),
                    "pip30" => fit(&photo, m, frame, m, area),
                    "resize540" => fit(&photo, m, frame, small, (0, 0, 960, 540)),
                    "green" => key(frame, m, &back, &lut),
                    "scene" => {
                        frame[..w*h].fill(16);
                        frame[w*h..].fill(128);
                        fit(&second, other, frame, m, (0, 0, w, h));
                        mirror(frame, m);
                        clear(frame, m, area);
                        fit(&keyed, m, frame, m, area);
                    }
                    "prepare" => prepare(frame, m, &mut input, &mut g),
                    "replace_pixels"|"blur_pixels" => background(frame, m, &mask, &guide, (name == "replace_pixels").then_some(&back)),
                    _ => {
                        let (mut a, luma) = model.mask(frame, m)?;
                        history.refine(&mut a, &luma, 1000+33*n);
                        background(frame, m, &a, &luma, (name == "replace_ai").then_some(&back));
                    }
                }
                let ms = start.elapsed().as_secs_f64()*1000.;
                if name == "prepare" && (g != guide || input != tensor) {
                    return fail("Input tensor or guide differs")
                }
                if n >= 6 {
                    let (mut count, mut peak) = (0, 0);
                    if reference != output {
                        for (&a, &b) in reference.iter().zip(&output) {
                            if a != b {
                                count += 1;
                                peak = peak.max(a.abs_diff(b));
                            }
                        }
                    }
                    writeln!(csv, "{h},{name},{},{ms:.6},{count},{peak}", n-6).map_err(|_|E_FAIL)?;
                    if peak>1 {
                        return fail(&format!("Output drift at {h} {name}, {count} bytes, peak {peak}"))
                    }
                }
            }
            eprintln!("{h} {name}");
        }
    }
    Ok(())
}

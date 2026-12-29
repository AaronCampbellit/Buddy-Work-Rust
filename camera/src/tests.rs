use super::*;
#[test]
fn mode_validation_and_fractional_clock() {
    assert!(Mode::new(1, 2, 30, 1).is_err());
    assert!(Mode::new(1280, 720, 0, 1).is_err());
    assert!(Mode::new(usize::MAX-1, 720, 60, 1).is_err());
    let m = Mode::new(640, 480, 60000, 1001).unwrap();
    assert_eq!(m.time(60000), 10_010_000_000);
    assert_eq!(m.blob().len(), 24);
    assert!(m.same(Mode {
        num: 120000, den: 2002, ..m
    }));
}
#[test]
fn check_legacy_configs_and_quotes() {
    let base = r#"0 35 15 30 65280 0 0 1581870 16777215 "" "" "Be \"right\" back""#;
    let scene = r#"1 2 16777215 12 "Test" 0 1 15 "" 0 0 -1 3 30 0 """#;
    for (v, tail) in [(1, ""), (2, scene), (3, &format!("{scene} 0 1")[..]), (4, &format!("{scene} 1 0 1")[..])] {
        Config::parse(&format!("{v} {base} {tail}")).unwrap();
    }
    assert!(Config::parse(&format!("4 {base} {scene} 1 0 3")).is_err());
    assert!(Config::parse(&format!("1 {base} extra")).is_err());
    assert_eq!(tokens(r#"effects "C:\\Test name\\file.dat""#).unwrap()[1], r"C:\Test name\file.dat");
    assert!(tokens("effects \"unterminated").is_err());
}
#[test]
fn mirror_odd_chroma_pairs_and_vector_tails() {
    for w in (2..=130).step_by(2) {
        let m = Mode::new(w, 6, 30, 1).unwrap();
        let mut f: Vec<_ >= (0..m.bytes()).map(|x|x as u8).collect();
        let orig = f.clone();
        mirror(&mut f, m);
        for y in 0..9 {
            for x in 0..w {
                let i = if y<6 {
                    w-1-x
                } else {
                    w-2-(x&!1)+x%2
                };
                assert_eq!(f[y*w+x], orig[y*w+i]);
            }
        }
        mirror(&mut f, m);
        assert_eq!(orig, f);
    }
}
#[test]
fn resize_keeps_aspect_and_nv12_alignment() {
    let a = Mode::new(24, 18, 30, 1).unwrap();
    let b = Mode::new(40, 18, 30, 1).unwrap();
    let src: Vec<_ >= (0..a.bytes()).map(|i|i as u8).collect();
    let mut dst = b.black();
    fit(&src, a, &mut dst, b, (0, 0, b.w, b.h));
    for (l, r) in src.chunks_exact(24).zip(dst.chunks_exact(40)) {
        assert_eq!(l, &r[8..32]);
    }
}
#[test]
fn constant_rolling_blur_and_foreground() {
    let m = Mode::new(322, 182, 30, 1).unwrap();
    let mut f = vec![144;m.bytes()];
    let orig = f.clone();
    background(&mut f, m, &vec![0.;N], &[], None);
    assert_eq!(f, orig);
    verify::quality().unwrap();
}
#[test]
fn neutral_black_input() {
    let m = Mode::new(2, 2, 30, 1).unwrap();
    let mut x = vec![0.;3*N];
    let mut guide = vec![0.;N];
    prepare(&m.black(), m, &mut x, &mut guide);
    assert!(x.iter().all(|&v|v == -1.));
}
#[test]
fn chroma_lookup() {
    let m = Mode::new(16, 16, 30, 1).unwrap();
    let lut = drawing::lut(65280, 35, 15, 30, m);
    let [_, u, v] = drawing::yuv([0, 255, 0], m);
    let mut f = m.black();
    for xy in f[m.w*m.h..].chunks_exact_mut(2) {
        xy.copy_from_slice(&[u.round() as u8, v.round() as u8])
    }
    let bg = vec![55;m.bytes()];
    key(&mut f, m, &bg, &lut);
    assert_eq!(f, bg);
}
#[test]
fn fixture_control_state() -> Result<()> {
    let _r = Runtime::enter()?;
    let mut host = Host::new(Selection::default(), Some(Mode::new(320, 180, 30, 1)?), "", true, false, false, true)?;
    host.tick();
    assert!(host.command("preview-camera")?["preview"].as_str().unwrap().starts_with("data:image/bmp;base64,Qk"));
    assert_eq!(host.command("freeze")?["state"], "frozen");
    assert!(host.command("effects \"missing.file\"").is_err());
    assert_eq!(host.command("status")?["state"], "frozen");
    assert_eq!(host.command("standby")?["state"], "standby");
    assert!(host.command("preview-camera").is_err());
    host.command("resume")?;
    host.tick();
    assert_eq!(host.command("status")?["state"], "live");
    assert!(host.command("bad-command").is_err());
    Ok(())
}

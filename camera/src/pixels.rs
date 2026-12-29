use crate::common::Mode;
pub const N: usize = 192*192;
pub type Rect = (usize, usize, usize, usize);
pub fn corner(m: Mode, w: usize, h: usize, c: usize) -> Rect {
    let d = m.w.min(m.h)/40&!1;
    let w = w.min(m.w-2*d)&!1;
    let h = h.min(m.h-2*d)&!1;
    (if c%2 == 1 {
        m.w-w-d
    } else {
        d
    },
    if c>1 {
        m.h-h-d
    } else {
        d
    },
    w, h)
}

pub fn clear(f: &mut [u8], m: Mode, (x, y, w, h): Rect) {
    for s in 1..=2 {
        for j in 0..h/s {
            let a = ((s-1)*m.h+y/s+j)*m.w+x;
            f[a..a+w].fill(if s == 2 {
                128
            } else if m.full {
                0
            } else {
                16
            })
        }
    }
}

pub fn mirror(f: &mut [u8], m: Mode) {
    assert_eq!(f.len(), m.bytes());
    #[cfg(target_arch="x86_64")]
    if is_x86_feature_detected!("ssse3") {
        unsafe {
            return fast_mirror(f, m)
        }
    }
    for (y, row) in f.chunks_exact_mut(m.w).enumerate() {
        flip(row, y >= m.h)
    }
}

fn flip(row: &mut [u8], uv: bool) {
    row.reverse();
    if uv {
        for pair in row.chunks_exact_mut(2) {
            pair.swap(0, 1)
        }
    }
}
#[cfg(target_arch="x86_64")]
#[target_feature(enable="ssse3")]
unsafe fn fast_mirror(f: &mut [u8], m: Mode) {
    use std::arch::x86_64::*;
    let ymask = _mm_setr_epi8(15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0);
    let uvmask = _mm_setr_epi8(14, 15, 12, 13, 10, 11, 8, 9, 6, 7, 4, 5, 2, 3, 0, 1);
    for (y, row) in f.chunks_exact_mut(m.w).enumerate() {
        let mask = if y<m.h {
            ymask
        } else {
            uvmask
        };
        let (mut l, mut r) = (0, m.w);
        // Each load/store covers a disjoint 16-byte block inside this row.
        while r-l >= 32 {
            r -= 16;
            unsafe {
                let a = row.as_mut_ptr().add(l).cast();
                let b = row.as_mut_ptr().add(r).cast();
                let left = _mm_loadu_si128(a);
                let right = _mm_loadu_si128(b);
                _mm_storeu_si128(a, _mm_shuffle_epi8(right, mask));
                _mm_storeu_si128(b, _mm_shuffle_epi8(left, mask));
            }
            l += 16;
        }
        flip(&mut row[l..r], y >= m.h)
    }
}

pub fn fit(src: &[u8], sm: Mode, dst: &mut [u8], dm: Mode, (x, y, w, h): Rect) {
    if w == 0 || h == 0 {
        return
    }
    let scale = (w as f64/sm.w as f64).min(h as f64/sm.h as f64);
    let nw = ((sm.w as f64*scale) as usize&!1).max(2);
    let nh = ((sm.h as f64*scale) as usize&!1).max(2);
    let area = ((x+(w-nw)/2)&!1, (y+(h-nh)/2)&!1, nw, nh);
    scale_plane::<1>(src, sm, dst, dm, area);
    scale_plane::<2>(src, sm, dst, dm, area);
}

fn scale_plane<const S: usize>(src: &[u8], sm: Mode, dst: &mut [u8], dm: Mode, (x, y, w, h): Rect) {
    let axis = |i: usize, from: usize, to: usize| {
        let end = from/S-1;
        let p = ((i as f64+0.5)*from as f64/to as f64-0.5).clamp(0., end as f64);
        let a = p as usize;
        (a, (a+1).min(end), p-a as f64)
    };
    let xs: Vec<_ >= (0..w/S).map(|i|axis(i, sm.w, w)).collect();
    for j in 0..h/S {
        let (a, b, v) = axis(j, sm.h, h);
        let row = |i: usize| {
            let start = ((S-1)*sm.h+i)*sm.w;
            &src[start..start+sm.w]
        };
        let (top, bot) = (row(a), row(b));
        let d = ((S-1)*dm.h+y/S+j)*dm.w+x;
        for (pix, &(l, r, u)) in dst[d..d+w].chunks_exact_mut(S).zip(&xs) {
            for c in 0..S {
                let l = l*S+c;
                let r = r*S+c;
                let a = top[l] as f64*(1.-u)+top[r] as f64*u;
                let b = bot[l] as f64*(1.-u)+bot[r] as f64*u;
                pix[c] = (a*(1.-v)+b*v+0.5) as u8;
            }
        }
    }
}

#[inline]pub fn mix(f: u8, b: u8, a: u32) -> u8 {
    ((f as u32*a+b as u32*(255-a)+127)/255) as u8
}

pub fn key(f: &mut [u8], m: Mode, bg: &[u8], lut: &[u8]) {
    let w = m.w;
    for y in 0..m.h/2 {
        for x in (0..w).step_by(2) {
            let p = 2*y*w+x;
            let u = (m.h+y)*w+x;
            let k = (256*f[u] as usize+f[u+1] as usize)*3;
            let a = lut[k] as u32;
            for i in [p, p+1, p+w, p+w+1] {
                f[i] = mix(f[i], bg[i], a)
            }
            f[u] = mix(lut[k+1], bg[u], a);
            f[u+1] = mix(lut[k+2], bg[u+1], a)
        }
    }
}
#[derive(Clone, Copy)]
struct Axis(usize, usize, f32);
fn axis(p: f32, size: usize) -> Axis {
    let p = p.clamp(0., (size-1) as f32);
    let a = p as usize;
    Axis(a, (a+1).min(size-1), p-a as f32)
}

#[inline]fn bilinear(a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) -> f32 {
    (a*(1.-x)+b*x)*(1.-y)+(c*(1.-x)+d*x)*y
}

#[cfg(test)]
#[inline]fn sample<const S: usize>(f: &[u8], off: usize, w: usize, Axis(l, r, x): Axis, Axis(t, b, y): Axis) -> f32 {
    let p = off+t*w;
    let q = off+b*w;
    bilinear(f[p+l*S] as _, f[p+r*S] as _, f[q+l*S] as _, f[q+r*S] as _, x, y)
}

fn grid(n: usize, chroma: bool) -> Vec<Axis> {
    (0..384).map(|i| {
        let p = (i as f32*0.5+0.25)*n as f32/192.-0.5;
        if chroma {
            axis((p-0.5)*0.5, n/2)
        } else {
            axis(p, n)
        }
    }).collect()
}

pub fn prepare(f: &[u8], m: Mode, input: &mut [f32], guide: &mut [f32]) {
    let (xs, ys, cx, cy) = (grid(m.w, false), grid(m.h, false), grid(m.w, true), grid(m.h, true));
    let (kr, kb) = if m.matrix == 2 {
        (0.299f32, 0.114f32)
    } else {
        (0.2126, 0.0722)
    };
    let (base, sy, sc) = if m.full {
        (0., 1., 1.)
    } else {
        (16., 255./219., 255./224.)
    };
    let (luma, chroma) = f.split_at(m.w*m.h);
    let normal = |x: f32|x.clamp(0., 255.)/127.5-1.;
    // Sample each source row once. Keep the four additions in the same
    // order as the reference tensor, including the factor of one quarter.
    for y in 0..192 {
        let mut pixels = [[0f32; 3];192];
        for j in 2*y..2*y+2 {
            let Axis(t,b,ty) = ys[j];
            let Axis(ct,cb,tc) = cy[j];
            let row = |i: usize| i*m.w..(i+1)*m.w;
            let (a,d) = (&luma[row(t)], &luma[row(b)]);
            let (e,g) = (&chroma[row(ct)], &chroma[row(cb)]);
            for (pixel,(xx,cc)) in pixels.iter_mut().zip(xs.chunks_exact(2).zip(cx.chunks_exact(2))) {
                for i in 0..2 {
                    let Axis(l,r,x) = xx[i];
                    pixel[0] += bilinear(a[l] as _,a[r] as _,d[l] as _,d[r] as _,x,ty)*0.25;
                    let Axis(l,r,x) = cc[i];
                    let (l,r) = (2*l,2*r);
                    for c in 0..2 {
                        pixel[c+1] += bilinear(e[l+c] as _,e[r+c] as _,g[l+c] as _,g[r+c] as _,x,tc)*0.25;
                    }
                }
            }
        }
        for (x,[mut yy, mut u, mut v]) in pixels.into_iter().enumerate() {
            let p = y*192+x;
            guide[p] = yy/255.;
            yy = (yy-base)*sy;
            u = (u-128.)*sc;
            v = (v-128.)*sc;
            let r = yy+2.*(1.-kr)*v;
            let b = yy+2.*(1.-kb)*u;
            let g = (yy-kr*r-kb*b)/(1.-kr-kb);
            input[p] = normal(r);
            input[p+N] = normal(g);
            input[p+2*N] = normal(b);
        }
    }
}

fn box_pass(data: &mut [u8], w: usize, h: usize, s: usize) {
    let mut temp = vec![0;data.len()];
    let stride = w*s;
    let mut sums = vec![0u32;stride];
    for _ in 0..3 {
        for y in 0..h {
            for c in 0..s {
                let start = y*stride+c;
                let mut sum = (0usize..7).map(|i|data[start+i.saturating_sub(3).min(w-1)*s] as u32).sum::<u32>();
                for x in 0..w {
                    temp[start+x*s] = ((sum+3)/7) as u8;
                    sum += data[start+(x+4).min(w-1)*s] as u32;
                    sum -= data[start+x.saturating_sub(3)*s] as u32;
                }
            }
        }
        sums.fill(0);
        for i in 0usize..7 {
            let row = i.saturating_sub(3).min(h-1)*stride;
            for (v, t) in sums.iter_mut().zip(&temp[row..]) {
                *v += *t as u32
            }
        }
        for y in 0..h {
            let a = (y+4).min(h-1)*stride;
            let b = y.saturating_sub(3)*stride;
            for x in 0..stride {
                data[y*stride+x] = ((sums[x]+3)/7) as u8;
                sums[x] += temp[a+x] as u32;
                sums[x] -= temp[b+x] as u32;
            }
        }
    }
}

fn reduce(f: &[u8], m: Mode, rw: usize, rh: usize) -> Vec<u8> {
    let mut out = vec![0;rw*rh*3/2];
    for s in 1..=2 {
        let (sw, sh, dw, dh) = (m.w/s, m.h/s, rw/s, rh/s);
        let start = (s-1)*rw*rh;
        for y in 0..dh {
            let y0 = y*sh/dh;
            let sy = (y+1)*sh/dh-y0;
            let top = ((s-1)*m.h+y0+sy/4)*m.w;
            let bot = ((s-1)*m.h+y0+sy*3/4)*m.w;
            for x in 0..dw {
                let x0 = x*sw/dw;
                let sx = (x+1)*sw/dw-x0;
                for c in 0..s {
                    let l = (x0+sx/4)*s+c;
                    let r = (x0+sx*3/4)*s+c;
                    out[start+y*rw+x*s+c] = ((f[top+l] as u32+f[top+r] as u32+f[bot+l] as u32+f[bot+r] as u32+2)/4) as u8;
                }
            }
        }
        box_pass(&mut out[start..start+dw*dh*s], dw, dh, s);
    }
    out
}

fn coords(n: usize, from: usize) -> Vec<Axis> {
    let scale = from as f32/n as f32;
    (0..n/2).map(|i|axis((i*2+1) as f32*scale-0.5, from)).collect()
}

// The old sampler evaluated the same horizontal lerps on every output row.
// Cache two rows per plane. Keep f32 intermediates and the exact arithmetic
// order so a change in resolution cannot shift the blur or its rounding.
fn expand<const S: usize>(src: &[u8], rw: usize, dst: &mut [u8], m: Mode) {
    let xs = coords(m.w, rw / S);
    let ys = coords(m.h, src.len() / rw);
    let mut rows = [vec![0f32; m.w], vec![0f32; m.w]];
    let mut valid = [usize::MAX; 2];
    for (y, Axis(t, b, v)) in ys.into_iter().enumerate() {
        // Adjacent source rows have different parity unless both clamp to the edge.
        for i in [t, b] {
            if valid[i % 2] == i { continue; }
            let input = &src[i * rw..(i + 1) * rw];
            for (out, &Axis(l, r, u)) in rows[i % 2].chunks_exact_mut(2).zip(&xs) {
                for c in 0..S {
                    out[c] = input[l*S+c] as f32 * (1.-u) + input[r*S+c] as f32 * u;
                }
                if S == 1 { out[1] = out[0]; }
            }
            valid[i % 2] = i;
        }
        let p = y * (2 / S) * m.w;
        let row = &mut dst[p..p + m.w];
        for ((out, &a), &b) in row.iter_mut().zip(&rows[t % 2]).zip(&rows[b % 2]) {
            *out = (a * (1.-v) + b * v + 0.5) as u8;
        }
        if S == 1 { dst.copy_within(p..p+m.w, p+m.w); }
    }
}

fn blurred(f: &[u8], m: Mode) -> Vec<u8> {
    let (rw, rh) = ((m.w/8 & !1).max(2), (m.h/8 & !1).max(2));
    let data = reduce(f, m, rw, rh);
    let mut full = vec![0; f.len()];
    let (y, uv) = full.split_at_mut(m.w*m.h);
    expand::<1>(&data[..rw*rh], rw, y, m);
    expand::<2>(&data[rw*rh..], rw, uv, m);
    full
}

#[derive(Copy, Clone, PartialEq)]
enum Region { Foreground, Background, Edge }

pub fn background(f: &mut [u8], m: Mode, mask: &[f32], guide: &[f32], replace: Option<&[u8]>) {
    let (w, h) = (m.w, m.h);
    let blur;
    let bg = match replace {
        Some(bytes) => bytes,
        None => { blur = blurred(f, m); &blur }
    };
    let xs = coords(w, 192);
    let ys = coords(h, 192);
    // Group output pairs sharing the same four mask taps. If all taps lie
    // outside the guide band on the same side, bilinear interpolation cannot
    // enter it. Leave a margin for floating point roundoff near both bounds.
    let mut columns = Vec::with_capacity(192);
    for (x, axis) in xs.iter().enumerate() {
        if x == 0 || xs[x-1].0 != axis.0 { columns.push((x, axis.0, axis.1)); }
    }
    let mut runs = Vec::with_capacity(192);
    let mut prev = usize::MAX;
    for (y, Axis(t, b, v)) in ys.into_iter().enumerate() {
        if t != prev {
            prev = t;
            runs.clear();
            let mut last = None;
            for &(x,l,r) in &columns {
                let taps = [mask[t*192+l],mask[t*192+r],mask[b*192+l],mask[b*192+r]];
                let region = if taps.iter().all(|&a| a <= 0.349) { Region::Background }
                    else if taps.iter().all(|&a| a >= 0.951) { Region::Foreground }
                    else { Region::Edge };
                if Some(region) != last {
                    runs.push((x, region));
                    last = Some(region);
                }
            }
            runs.push((w/2, Region::Foreground));
        }
        let top = 2*y*w;
        let chroma = (h+y)*w;
        for pair in runs.windows(2) {
            let (start, region) = pair[0];
            let end = pair[1].0;
            match region {
                Region::Foreground => continue,
                Region::Background => {
                    for row in [top, top+w, chroma] {
                        let range = row+2*start..row+2*end;
                        f[range.clone()].copy_from_slice(&bg[range]);
                    }
                    continue
                }
                Region::Edge => {}
            }
            for (i,&Axis(l,r,u)) in xs[start..end].iter().enumerate() {
                let x = start+i;
                let p = top+x*2;
                let uv = chroma+x*2;
                let mut a = bilinear(mask[t*192+l], mask[t*192+r], mask[b*192+l], mask[b*192+r], u, v);
                if !guide.is_empty() && a>0.35 && a<0.95 {
                    let luma = (f[p] as u32+f[p+1] as u32+f[p+w] as u32+f[p+w+1] as u32) as f32/1020.;
                    let (mut sum, mut weight) = (0., 0.);
                    for (j, wy) in [(t, 1.-v), (b, v)] {
                        for (k, wx) in [(l, 1.-u), (r, u)] {
                            let q = j*192+k;
                            let d = luma-guide[q];
                            let k = wx*wy/(0.0025+d*d);
                            sum += mask[q]*k;
                            weight += k;
                        }
                    }
                    if weight>0. { a = sum/weight; }
                }
                a = ((a-0.45)/0.4).clamp(0., 1.);
                a = a*a*(3.-2.*a);
                let a = (a*255.+0.5) as u32;
                if a != 255 {
                    for idx in [p,p+1,p+w,p+w+1,uv,uv+1] {
                        f[idx] = if a == 0 { bg[idx] } else { mix(f[idx],bg[idx],a) };
                    }
                }
            }
        }
    }
}
#[derive(Default)]
pub struct Matte {
    prev: Vec<f32>, guide: Vec<f32>, updated: u64,
    labels: Vec<usize>, queue: Vec<usize>, sizes: Vec<usize>, motion: Vec<u8>
}

impl Matte {
    pub fn refine(&mut self, a: &mut [f32], g: &[f32], now: u64) {
        let (labels, sizes, q) = (&mut self.labels, &mut self.sizes, &mut self.queue);
        labels.resize(N, usize::MAX);
        labels.fill(usize::MAX);
        sizes.clear();
        for i in 0..N {
            if a[i]<0.5 || labels[i] != usize::MAX {
                continue
            }
            q.clear();
            q.push(i);
            labels[i] = sizes.len();
            let mut k = 0;
            while k<q.len() {
                let p = q[k];
                k += 1;
                let mut add = |j: usize| {
                    if a[j] >= 0.5 && labels[j] == usize::MAX {
                        labels[j] = sizes.len();
                        q.push(j)
                    }
                };
                if p%192>0 {
                    add(p-1)
                }
                if p%192<191 {
                    add(p+1)
                }
                if p >= 192 {
                    add(p-192)
                }
                if p<N-192 {
                    add(p+192)
                }
            }
            sizes.push(q.len());
        }
        let min = (sizes.iter().max().copied().unwrap_or(0)/100).clamp(4, 48);
        let history = self.prev.len() == N && now >= self.updated && now-self.updated<150;
        // The original 3x3 motion test computed the same absolute differences
        // up to nine times. Dilate threshold flags horizontally, then vertically.
        if history {
            self.motion.resize(N + 384, 0);
            for y in 0..192 {
                let p = y*192;
                let mut changed = [0u8;194];
                for x in 0..192 {
                    changed[x+1] = ((g[p+x]-self.guide[p+x]).abs() >= 0.025) as u8;
                }
                for x in 0..192 {
                    self.motion[p+192+x] = changed[x] | changed[x+1] | changed[x+2];
                }
            }
        }
        for i in 0..N {
            if labels[i] != usize::MAX && sizes[labels[i]]<min {
                a[i] = 0.
            }
            if history && (a[i]-self.prev[i]).abs()<0.2 &&
                (self.motion[i] | self.motion[i+192] | self.motion[i+384]) == 0 {
                a[i] = a[i]*0.45+self.prev[i]*0.55;
            }
        }
        self.prev.clear();
        self.prev.extend_from_slice(a);
        self.guide.clear();
        self.guide.extend_from_slice(g);
        self.updated = now;
    }
}

#[cfg(test)]
mod background_tests {
    use super::*;

    #[test]
    fn cached_blur_matches_direct_sample_at_edges_and_odd_chroma_sizes() {
        for (w, h) in [(2,2), (34,18), (322,182), (1280,720), (1920,1080)] {
            let m = Mode::new(w,h,30,1).unwrap();
            let frame: Vec<_> = (0..m.bytes()).map(|i| (i*37+i/17) as u8).collect();
            let fast = blurred(&frame, m);
            let (rw,rh) = ((w/8 & !1).max(2), (h/8 & !1).max(2));
            let small = reduce(&frame, m, rw, rh);
            let (xs, ys) = (coords(w, rw), coords(h, rh));
            let (cx, cy) = (coords(w, rw/2), coords(h, rh/2));
            for y in 0..h/2 {
                for x in 0..w/2 {
                    let p = 2*(y*w+x);
                    let uv = (h+y)*w+2*x;
                    let luma = (sample::<1>(&small, 0, rw, xs[x], ys[y])+0.5) as u8;
                    assert_eq!([fast[p],fast[p+1],fast[p+w],fast[p+w+1]], [luma;4]);
                    for c in 0..2 {
                        let expected = (sample::<2>(&small, rw*rh+c, rw, cx[x], cy[y])+0.5) as u8;
                        assert_eq!(fast[uv+c],expected);
                    }
                }
            }
        }
    }

    #[test]
    fn motion_gate_tracks_diagonal_neighbors_without_wrapping_rows() {
        let mut matte = Matte::default();
        let mut guide = vec![0.5;N];
        let mut mask = vec![1.;N];
        matte.refine(&mut mask,&guide,1000);
        for i in [0, 191, 192*80+17, 192*185, N-1] {
            guide[i] = 0.6;
        }
        mask.fill(0.9);
        matte.refine(&mut mask,&guide,1033);
        for i in 0..N {
            let (x,y) = (i%192,i/192);
            let motion = (y.saturating_sub(1)..=(y+1).min(191)).any(|r| {
                (x.saturating_sub(1)..=(x+1).min(191)).any(|c|guide[r*192+c]>0.5)
            });
            assert_eq!(mask[i], if motion {0.9} else {0.9*0.45+0.55});
        }
        mask.fill(0.8);
        matte.refine(&mut mask,&guide,1066);
        assert!(mask[191]>0.8);
    }

    #[test]
    fn confident_spans_match_per_pair_blending() {
        let m = Mode::new(854,478,30,1).unwrap();
        let mut f: Vec<_> = (0..m.bytes()).map(|i| i as u8).collect();
        let bg: Vec<_> = f.iter().map(|&v| 255-v).collect();
        let mut expected = f.clone();
        let mask: Vec<_> = (0..N).map(|i| [0.349,0.351,0.45,0.67,0.85,0.949,0.951,1.,0.][(i/9+i/192)%9]).collect();
        let xs=coords(m.w,192);
        for (y,Axis(t,b,v)) in coords(m.h,192).into_iter().enumerate() {
            for (x,&Axis(l,r,u)) in xs.iter().enumerate() {
                let a = bilinear(mask[t*192+l],mask[t*192+r],mask[b*192+l],mask[b*192+r],u,v);
                let a = ((a-0.45)/0.4).clamp(0.,1.);
                let alpha = (a*a*(3.-2.*a)*255.+0.5) as u32;
                let p=2*(y*m.w+x);
                let uv=(m.h+y)*m.w+2*x;
                for i in [p,p+1,p+m.w,p+m.w+1,uv,uv+1] {
                    expected[i] = mix(f[i],bg[i],alpha);
                }
            }
        }
        background(&mut f,m,&mask,&[],Some(&bg));
        assert!(f==expected);
    }
}

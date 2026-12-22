//! Image filters for the plate analysis, written to match the Python prototype
//! [scipy.ndimage and scikit-image]: Gaussian (derivative) filters, the Sato
//! ridge filter, a vertical running median, labelling, hysteresis,
//! hole filling, thinning and the longest path through a skeleton.
//!
//! Images are grey `f32`, row by row: `d[y * w + x]`. Points are
//! `[row, col]` [the prototype's order] unless named otherwise.

use rayon::prelude::*;

#[derive(Clone, Debug)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub d: Vec<f32>,
}

impl Gray {
    pub fn new(w: usize, h: usize) -> Self {
        Gray {
            w,
            h,
            d: vec![0.0; w * h],
        }
    }

    /// From the column-major `f64` image the rest of HypoPhocus uses.
    pub fn from_image(im: &crate::image::Image) -> Self {
        let (w, h) = (im.cols, im.rows);
        let mut d = vec![0.0f32; w * h];
        d.par_chunks_mut(32 * w).enumerate().for_each(|(b, part)| {
            for x in 0..w {
                let c = &im.data[x * h + b * 32..];
                for (y, row) in part.chunks_mut(w).enumerate() {
                    row[x] = c[y] as f32;
                }
            }
        });
        Gray { w, h, d }
    }

    #[inline(always)]
    pub fn at(&self, y: usize, x: usize) -> f32 {
        self.d[y * self.w + x]
    }

    /// Bilinear value at (row, col) [from 0]; outside, the border repeats
    /// [scipy's map_coordinates, order 1, mode "nearest"].
    #[inline]
    pub fn bilinear(&self, r: f64, c: f64) -> f64 {
        if !(r.is_finite() && c.is_finite()) {
            return f64::NAN;
        }
        let r = r.clamp(0.0, (self.h - 1) as f64);
        let c = c.clamp(0.0, (self.w - 1) as f64);
        let (r0, c0) = (r.floor() as usize, c.floor() as usize);
        let (r1, c1) = ((r0 + 1).min(self.h - 1), (c0 + 1).min(self.w - 1));
        let (fr, fc) = (r - r0 as f64, c - c0 as f64);
        let v = |y: usize, x: usize| self.at(y, x) as f64;
        (1.0 - fr) * ((1.0 - fc) * v(r0, c0) + fc * v(r0, c1))
            + fr * ((1.0 - fc) * v(r1, c0) + fc * v(r1, c1))
    }

    /// Median and robust spread [1.4826 x median absolute deviation].
    pub fn median_mad(&self) -> (f32, f32) {
        let m = median_f32(&mut self.d.clone());
        let mut dev: Vec<f32> = self.d.iter().map(|v| (v - m).abs()).collect();
        (m, 1.4826 * median_f32(&mut dev))
    }

    /// Robust z-score: (v - median) / spread.
    pub fn zscore(&mut self) {
        let (m, s) = self.median_mad();
        let s = if s > 0.0 { s } else { 1.0 };
        self.d.par_iter_mut().for_each(|v| *v = (*v - m) / s);
    }
}

/// Median as numpy gives it [mean of the two middle values when even].
pub fn median_f32(v: &mut [f32]) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    let cmp = |a: &f32, b: &f32| a.total_cmp(b);
    let (_, &mut hi, _) = v.select_nth_unstable_by(n / 2, cmp);
    if n % 2 == 1 {
        hi
    } else {
        let lo = v[..n / 2].iter().copied().fold(f32::NEG_INFINITY, f32::max);
        0.5 * (lo + hi)
    }
}

/// Median of f64 values, NaN ignored [numpy's nanmedian]; NaN when none.
pub fn nanmedian(v: &[f64]) -> f64 {
    let mut x: Vec<f64> = v.iter().copied().filter(|a| a.is_finite()).collect();
    let n = x.len();
    if n == 0 {
        return f64::NAN;
    }
    x.sort_by(f64::total_cmp);
    if n % 2 == 1 {
        x[n / 2]
    } else {
        0.5 * (x[n / 2 - 1] + x[n / 2])
    }
}

/// Value at percentile `p` [0-100] with linear interpolation, as numpy.
pub fn percentile(v: &[f32], p: f64) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    let pos = p / 100.0 * (n - 1) as f64;
    let k = pos.floor() as usize;
    let f = (pos - k as f64) as f32;
    let mut x = v.to_vec();
    let cmp = |a: &f32, b: &f32| a.total_cmp(b);
    let (_, &mut a, rest) = x.select_nth_unstable_by(k, cmp);
    if f == 0.0 || rest.is_empty() {
        return a;
    }
    let b = rest.iter().copied().fold(f32::INFINITY, f32::min);
    a + f * (b - a)
}

/// scipy's Gaussian kernel of derivative `order` [0, 1 or 2], truncated
/// at 4 sigma, already reversed for correlation.
fn gauss_kernel(sigma: f64, order: usize) -> Vec<f64> {
    let r = (4.0 * sigma + 0.5) as i64;
    let s2 = sigma * sigma;
    let xs: Vec<f64> = (-r..=r).map(|x| x as f64).collect();
    let mut phi: Vec<f64> = xs.iter().map(|x| (-0.5 * x * x / s2).exp()).collect();
    let sum: f64 = phi.iter().sum();
    phi.iter_mut().for_each(|p| *p /= sum);
    let k: Vec<f64> = match order {
        0 => phi,
        1 => xs.iter().zip(&phi).map(|(x, p)| -x / s2 * p).collect(),
        _ => xs
            .iter()
            .zip(&phi)
            .map(|(x, p)| (x * x / (s2 * s2) - 1.0 / s2) * p)
            .collect(),
    };
    k.into_iter().rev().collect()
}

/// Index into 0..n with scipy's "reflect" border [d c b a | a b c d].
#[inline(always)]
fn reflect(i: i64, n: usize) -> usize {
    let n = n as i64;
    if n == 1 {
        return 0;
    }
    let p = 2 * n;
    let mut i = i.rem_euclid(p);
    if i >= n {
        i = p - 1 - i;
    }
    i as usize
}

/// Index with the "nearest" border [a a a | a b c d].
#[inline(always)]
fn nearest(i: i64, n: usize) -> usize {
    i.clamp(0, n as i64 - 1) as usize
}

/// 1D correlation of a row-major image along x [`axis_x`] or y.
fn correlate1d(src: &Gray, k: &[f64], axis_x: bool) -> Gray {
    let (w, h) = (src.w, src.h);
    let r = (k.len() / 2) as i64;
    let mut out = Gray::new(w, h);
    if axis_x {
        out.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let s = &src.d[y * w..(y + 1) * w];
            // The row with its reflected borders; then term by term, which
            // the processor does several pixels at a time
            let ext: Vec<f64> = (-r..0)
                .map(|x| s[reflect(x, w)])
                .chain(s.iter().copied())
                .chain((0..r).map(|x| s[reflect(w as i64 + x, w)]))
                .map(f64::from)
                .collect();
            const PART: usize = 256;
            let mut acc = [0.0f64; PART];
            for (b, part) in row.chunks_mut(PART).enumerate() {
                let acc = &mut acc[..part.len()];
                acc.fill(0.0);
                for (j, kv) in k.iter().enumerate() {
                    let e = &ext[b * PART + j..][..part.len()];
                    for (a, v) in acc.iter_mut().zip(e) {
                        *a += kv * v;
                    }
                }
                for (p, a) in part.iter_mut().zip(acc.iter()) {
                    *p = *a as f32;
                }
            }
        });
    } else {
        out.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (j, kv) in k.iter().enumerate() {
                let yy = reflect(y as i64 + j as i64 - r, h);
                let s = &src.d[yy * w..(yy + 1) * w];
                let kv = *kv as f32;
                for x in 0..w {
                    row[x] += kv * s[x];
                }
            }
        });
    }
    out
}

/// Gaussian filter [scipy.ndimage.gaussian_filter with per-axis
/// derivative orders: `oy` along rows, `ox` along columns].
pub fn gaussian(src: &Gray, sigma: f64, oy: usize, ox: usize) -> Gray {
    let a = correlate1d(src, &gauss_kernel(sigma, oy), false);
    correlate1d(&a, &gauss_kernel(sigma, ox), true)
}

/// 1D Gaussian smoothing of a sequence [scipy.ndimage.gaussian_filter1d],
/// "nearest" border when `near`, "reflect" otherwise.
pub fn gauss1d(v: &[f64], sigma: f64, near: bool) -> Vec<f64> {
    let n = v.len();
    if n == 0 || sigma <= 0.0 {
        return v.to_vec();
    }
    let k = gauss_kernel(sigma, 0);
    let r = (k.len() / 2) as i64;
    (0..n)
        .map(|i| {
            k.iter()
                .enumerate()
                .map(|(j, kv)| {
                    let ii = i as i64 + j as i64 - r;
                    kv * v[if near { nearest(ii, n) } else { reflect(ii, n) }]
                })
                .sum()
        })
        .collect()
}

/// Sato tubeness for bright ridges [skimage.filters.sato with
/// black_ridges=False]: the largest over `sigmas` of sigma^2 times the
/// positive part of minus the smallest Hessian eigenvalue.
pub fn sato_bright(img: &Gray, sigmas: &[f64]) -> Gray {
    let mut best = Gray::new(img.w, img.h);
    for &s in sigmas {
        let hrr = gaussian(img, s, 2, 0);
        let hrc = gaussian(img, s, 1, 1);
        let hcc = gaussian(img, s, 0, 2);
        let s2 = (s * s) as f32;
        best.d.par_iter_mut().enumerate().for_each(|(i, b)| {
            let (a, bb, c) = (hrr.d[i], hrc.d[i], hcc.d[i]);
            let m = 0.5 * (a + c);
            let q = (0.25 * (a - c) * (a - c) + bb * bb).sqrt();
            let lmin = m - q;
            let v = s2 * (-lmin).max(0.0);
            if v > *b {
                *b = v;
            }
        });
    }
    best
}

/// Half-size image [scipy.ndimage.zoom by 0.5, order 1: output pixel i
/// sits at input i * (n - 1) / (m - 1)].
pub fn half(src: &Gray) -> Gray {
    let m = |n: usize| ((n as f64) * 0.5).round().max(1.0) as usize;
    let (w, h) = (m(src.w), m(src.h));
    let fy = if h > 1 {
        (src.h - 1) as f64 / (h - 1) as f64
    } else {
        0.0
    };
    let fx = if w > 1 {
        (src.w - 1) as f64 / (w - 1) as f64
    } else {
        0.0
    };
    let mut out = Gray::new(w, h);
    out.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            *v = src.bilinear(y as f64 * fy, x as f64 * fx) as f32;
        }
    });
    out
}

/// The vertical stripes of a photo: a running median over `win` rows and
/// 3 columns, computed on every `step`-th row [prototype's destripe:
/// median_filter(g[::step], (win // step, 3)), "nearest" border].
pub struct Stripes {
    /// Rows computed
    hs: usize,
    /// Row by row
    m: Vec<f32>,
}

impl Stripes {
    pub fn bytes(&self) -> usize {
        4 * self.m.len()
    }

    pub fn of(g: &Gray, win: usize, step: usize) -> Self {
        let (w, h) = (g.w, g.h);
        let hs = h.div_ceil(step);
        let k = (win / step).max(1);
        let before = (k / 2) as i64; // scipy: offsets -k/2 .. k - k/2 - 1
        let after = k as i64 - before - 1;
        let rank = (3 * k) / 2; // scipy's median: element size // 2 of sorted
        // The subsampled rows, column by column: read along memory
        let mut t = vec![0.0f32; w * hs];
        t.par_chunks_mut(64 * hs).enumerate().for_each(|(b, part)| {
            for r in 0..hs {
                let row = &g.d[r * step * w..(r * step + 1) * w];
                for (i, c) in part.chunks_mut(hs).enumerate() {
                    c[r] = row[b * 64 + i];
                }
            }
        });
        // Column medians over the subsampled rows
        let mut cols = vec![0.0f32; w * hs];
        cols.par_chunks_mut(hs).enumerate().for_each(|(x, out)| {
            let c = |x: usize| &t[x * hs..(x + 1) * hs];
            let cs = [
                c(nearest(x as i64 - 1, w)),
                c(x),
                c(nearest(x as i64 + 1, w)),
            ];
            let mut win: Vec<f32> = Vec::with_capacity(3 * k);
            for r in -before..=after {
                win.extend(cs.iter().map(|c| c[nearest(r, hs)]));
            }
            win.sort_unstable_by(f32::total_cmp);
            for (r, o) in out.iter_mut().enumerate() {
                *o = win[rank];
                // slide: row r - before out, row r + after + 1 in
                let (a, b) = (
                    nearest(r as i64 - before, hs),
                    nearest(r as i64 + after + 1, hs),
                );
                if a != b {
                    cs.iter().for_each(|c| swap_sorted(&mut win, c[a], c[b]));
                }
            }
        });
        let mut m = vec![0.0f32; w * hs];
        m.par_chunks_mut(w).enumerate().for_each(|(r, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = cols[x * hs + r];
            }
        });
        Stripes { hs, m }
    }

    /// The photo with values `px(index)` minus the stripes, stretched back
    /// to its `h` rows [zoom, order 1].
    pub fn removed(&self, w: usize, h: usize, px: impl Fn(usize) -> f32 + Sync) -> Gray {
        let f = if h > 1 {
            (self.hs - 1) as f64 / (h - 1) as f64
        } else {
            0.0
        };
        let mut out = Gray::new(w, h);
        out.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let p = y as f64 * f;
            let p0 = p.floor() as usize;
            let p1 = (p0 + 1).min(self.hs - 1);
            let t = (p - p0 as f64) as f32;
            let (a, b) = (
                &self.m[p0 * w..(p0 + 1) * w],
                &self.m[p1 * w..(p1 + 1) * w],
            );
            for x in 0..w {
                let m = (1.0 - t) * a[x] + t * b[x];
                row[x] = px(y * w + x) - m;
            }
        });
        out
    }
}

/// Replace one value `old` of a sorted list by `new`: only what lies
/// between them moves.
fn swap_sorted(v: &mut [f32], old: f32, new: f32) {
    let i = v.partition_point(|a| a.total_cmp(&old).is_lt());
    let j = v.partition_point(|a| a.total_cmp(&new).is_lt());
    if j > i {
        v.copy_within(i + 1..j, i);
        v[j - 1] = new;
    } else {
        v.copy_within(j..i, j + 1);
        v[j] = new;
    }
}

/// Remove vertical stripes [see `Stripes`].
pub fn destripe(g: &Gray, win: usize, step: usize) -> Gray {
    Stripes::of(g, win, step).removed(g.w, g.h, |i| g.d[i])
}

/// 2D median filter with a square window and "reflect" border [used on
/// small, coarse images only].
pub fn median_square(g: &Gray, size: usize) -> Gray {
    let r = (size / 2) as i64;
    let mut out = Gray::new(g.w, g.h);
    let mut buf = Vec::with_capacity(size * size);
    for y in 0..g.h {
        for x in 0..g.w {
            buf.clear();
            for dy in -r..size as i64 - r {
                for dx in -r..size as i64 - r {
                    buf.push(g.at(reflect(y as i64 + dy, g.h), reflect(x as i64 + dx, g.w)));
                }
            }
            buf.sort_by(f32::total_cmp);
            out.d[y * g.w + x] = buf[buf.len() / 2];
        }
    }
    out
}

/// Every `step`-th row and column.
pub fn subsample(g: &Gray, step: usize) -> Gray {
    let (w, h) = (g.w.div_ceil(step), g.h.div_ceil(step));
    let mut out = Gray::new(w, h);
    for y in 0..h {
        for x in 0..w {
            out.d[y * w + x] = g.at(y * step, x * step);
        }
    }
    out
}

/// Connected components of a mask [8- or 4-connected]; labels from 1,
/// 0 = background. Returns the labels and their count.
pub fn label(mask: &[bool], w: usize, h: usize, eight: bool) -> (Vec<u32>, u32) {
    let mut lab = vec![0u32; w * h];
    let mut n = 0u32;
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !mask[start] || lab[start] != 0 {
            continue;
        }
        n += 1;
        lab[start] = n;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (y, x) = ((i / w) as i64, (i % w) as i64);
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    if (dy == 0 && dx == 0) || (!eight && dy != 0 && dx != 0) {
                        continue;
                    }
                    let (yy, xx) = (y + dy, x + dx);
                    if yy < 0 || xx < 0 || yy >= h as i64 || xx >= w as i64 {
                        continue;
                    }
                    let j = yy as usize * w + xx as usize;
                    if mask[j] && lab[j] == 0 {
                        lab[j] = n;
                        stack.push(j);
                    }
                }
            }
        }
    }
    (lab, n)
}

/// Drop components of `size` or fewer pixels [skimage
/// remove_small_objects with max_size, 4-connected].
pub fn remove_small(mask: &[bool], w: usize, h: usize, size: usize) -> Vec<bool> {
    let (lab, n) = label(mask, w, h, false);
    let mut count = vec![0usize; n as usize + 1];
    for &l in &lab {
        count[l as usize] += 1;
    }
    lab.iter()
        .map(|&l| l != 0 && count[l as usize] > size)
        .collect()
}

/// Hysteresis: pixels above `lo` that are 4-connected to a pixel above `hi`.
pub fn hysteresis(v: &Gray, lo: f32, hi: f32) -> Vec<bool> {
    let low: Vec<bool> = v.d.iter().map(|&a| a > lo).collect();
    let (lab, n) = label(&low, v.w, v.h, false);
    let mut keep = vec![false; n as usize + 1];
    for (i, &l) in lab.iter().enumerate() {
        if l != 0 && v.d[i] > hi {
            keep[l as usize] = true;
        }
    }
    lab.iter().map(|&l| keep[l as usize]).collect()
}

/// A component: its pixels' box and mask, and the moments skimage uses.
#[derive(Clone, Debug)]
pub struct Region {
    /// Box: first row and column, height and width
    pub y0: usize,
    pub x0: usize,
    pub h: usize,
    pub w: usize,
    /// Mask of the box, row by row
    pub mask: Vec<bool>,
    pub area: usize,
    /// skimage axis_major_length and axis_minor_length
    pub major: f64,
    pub minor: f64,
}

/// Regions of a label image [labels 1..=n].
pub fn regions(lab: &[u32], n: u32, w: usize) -> Vec<Region> {
    let n = n as usize;
    let mut bb = vec![(usize::MAX, usize::MAX, 0usize, 0usize); n + 1];
    let mut mom = vec![[0f64; 6]; n + 1]; // n, sy, sx, syy, sxx, sxy
    for (i, &l) in lab.iter().enumerate() {
        if l == 0 {
            continue;
        }
        let (y, x) = (i / w, i % w);
        let b = &mut bb[l as usize];
        b.0 = b.0.min(y);
        b.1 = b.1.min(x);
        b.2 = b.2.max(y);
        b.3 = b.3.max(x);
        let m = &mut mom[l as usize];
        let (yf, xf) = (y as f64, x as f64);
        m[0] += 1.0;
        m[1] += yf;
        m[2] += xf;
        m[3] += yf * yf;
        m[4] += xf * xf;
        m[5] += xf * yf;
    }
    let mut out = Vec::with_capacity(n);
    for l in 1..=n {
        let (y0, x0, y1, x1) = bb[l];
        if y0 == usize::MAX {
            continue;
        }
        let (rh, rw) = (y1 - y0 + 1, x1 - x0 + 1);
        let mut mask = vec![false; rh * rw];
        for y in y0..=y1 {
            for x in x0..=x1 {
                if lab[y * w + x] == l as u32 {
                    mask[(y - y0) * rw + (x - x0)] = true;
                }
            }
        }
        let m = mom[l];
        let (cy, cx) = (m[1] / m[0], m[2] / m[0]);
        let vyy = m[3] / m[0] - cy * cy;
        let vxx = m[4] / m[0] - cx * cx;
        let vxy = m[5] / m[0] - cx * cy;
        let mid = 0.5 * (vyy + vxx);
        let q = (0.25 * (vyy - vxx).powi(2) + vxy * vxy).sqrt();
        out.push(Region {
            y0,
            x0,
            h: rh,
            w: rw,
            mask,
            area: m[0] as usize,
            major: 4.0 * (mid + q).max(0.0).sqrt(),
            minor: 4.0 * (mid - q).max(0.0).sqrt(),
        });
    }
    out
}

/// Fill holes: background not 4-connected to the box border becomes
/// foreground [scipy binary_fill_holes].
pub fn fill_holes(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut outside = vec![false; w * h];
    let mut stack = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if (y == 0 || x == 0 || y == h - 1 || x == w - 1) && !mask[y * w + x] {
                outside[y * w + x] = true;
                stack.push(y * w + x);
            }
        }
    }
    while let Some(i) = stack.pop() {
        let (y, x) = (i / w, i % w);
        let mut go = |j: usize| {
            if !mask[j] && !outside[j] {
                outside[j] = true;
                stack.push(j);
            }
        };
        if y > 0 {
            go(i - w);
        }
        if y + 1 < h {
            go(i + w);
        }
        if x > 0 {
            go(i - 1);
        }
        if x + 1 < w {
            go(i + 1);
        }
    }
    outside.iter().map(|o| !o).collect()
}

/// Thin a mask to a one-pixel skeleton [Zhang & Suen 1984].
pub fn skeletonize(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    // Pad by one so neighbours always exist
    let (pw, ph) = (w + 2, h + 2);
    let mut m = vec![false; pw * ph];
    for y in 0..h {
        for x in 0..w {
            m[(y + 1) * pw + x + 1] = mask[y * w + x];
        }
    }
    let mut del = Vec::new();
    loop {
        let mut changed = false;
        for pass in 0..2 {
            del.clear();
            for y in 1..ph - 1 {
                for x in 1..pw - 1 {
                    let i = y * pw + x;
                    if !m[i] {
                        continue;
                    }
                    // p2..p9 clockwise from north
                    let p = [
                        m[i - pw],
                        m[i - pw + 1],
                        m[i + 1],
                        m[i + pw + 1],
                        m[i + pw],
                        m[i + pw - 1],
                        m[i - 1],
                        m[i - pw - 1],
                    ];
                    let b = p.iter().filter(|&&v| v).count();
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let a = (0..8).filter(|&k| !p[k] && p[(k + 1) % 8]).count();
                    if a != 1 {
                        continue;
                    }
                    let (p2, p4, p6, p8) = (p[0], p[2], p[4], p[6]);
                    let ok = if pass == 0 {
                        !(p2 && p4 && p6) && !(p4 && p6 && p8)
                    } else {
                        !(p2 && p4 && p8) && !(p2 && p6 && p8)
                    };
                    if ok {
                        del.push(i);
                    }
                }
            }
            for &i in &del {
                m[i] = false;
            }
            changed |= !del.is_empty();
        }
        if !changed {
            break;
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = m[(y + 1) * pw + x + 1];
        }
    }
    out
}

/// The longest of the shortest paths between skeleton end points, as
/// [row, col] pixels of the box. Empty for an empty skeleton.
pub fn longest_path(sk: &[bool], w: usize, h: usize) -> Vec<[f64; 2]> {
    let idx: Vec<usize> = (0..w * h).filter(|&i| sk[i]).collect();
    let n = idx.len();
    if n == 0 {
        return Vec::new();
    }
    let mut id = vec![usize::MAX; w * h];
    for (k, &i) in idx.iter().enumerate() {
        id[i] = k;
    }
    let mut nb: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    for (k, &i) in idx.iter().enumerate() {
        let (y, x) = ((i / w) as i64, (i % w) as i64);
        for dy in -1..=1i64 {
            for dx in -1..=1i64 {
                if dy == 0 && dx == 0 {
                    continue;
                }
                let (yy, xx) = (y + dy, x + dx);
                if yy < 0 || xx < 0 || yy >= h as i64 || xx >= w as i64 {
                    continue;
                }
                let j = id[yy as usize * w + xx as usize];
                if j != usize::MAX {
                    nb[k].push((
                        j,
                        if dy != 0 && dx != 0 {
                            std::f64::consts::SQRT_2
                        } else {
                            1.0
                        },
                    ));
                }
            }
        }
    }
    let mut ends: Vec<usize> = (0..n).filter(|&k| nb[k].len() == 1).collect();
    if ends.len() < 2 {
        ends = (0..n.min(2)).collect();
    }
    // Dijkstra from each end point
    let mut best: Option<(f64, Vec<usize>, usize)> = None; // dist, pred, target
    for &a in &ends {
        let mut dist = vec![f64::INFINITY; n];
        let mut pred = vec![usize::MAX; n];
        dist[a] = 0.0;
        let mut heap = std::collections::BinaryHeap::new();
        heap.push((std::cmp::Reverse(OrdF(0.0)), a));
        while let Some((std::cmp::Reverse(OrdF(d)), u)) = heap.pop() {
            if d > dist[u] {
                continue;
            }
            for &(v, wt) in &nb[u] {
                let nd = d + wt;
                if nd < dist[v] {
                    dist[v] = nd;
                    pred[v] = u;
                    heap.push((std::cmp::Reverse(OrdF(nd)), v));
                }
            }
        }
        for &b in &ends {
            if dist[b].is_finite() && best.as_ref().is_none_or(|bst| dist[b] > bst.0) {
                best = Some((dist[b], pred.clone(), b));
            }
        }
    }
    let Some((_, pred, b)) = best else {
        return vec![[(idx[0] / w) as f64, (idx[0] % w) as f64]];
    };
    let mut path = vec![b];
    while pred[*path.last().unwrap()] != usize::MAX {
        path.push(pred[*path.last().unwrap()]);
    }
    path.iter()
        .map(|&k| [(idx[k] / w) as f64, (idx[k] % w) as f64])
        .collect()
}

struct OrdF(f64);
impl PartialEq for OrdF {
    fn eq(&self, o: &Self) -> bool {
        self.0.total_cmp(&o.0).is_eq()
    }
}
impl Eq for OrdF {}
impl PartialOrd for OrdF {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for OrdF {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small image of uneven values.
    fn uneven(w: usize, h: usize) -> Gray {
        let mut g = Gray::new(w, h);
        let mut v = 12345u32;
        for d in &mut g.d {
            v = v.wrapping_mul(1_103_515_245).wrapping_add(12345);
            *d = ((v >> 16) % 200) as f32;
        }
        g
    }

    #[test]
    fn correlation_along_x_is_the_plain_sum() {
        // Narrower than the kernel, and wider than one part
        for w in [5, 300] {
            let g = uneven(w, 3);
            let k = gauss_kernel(2.0, 1);
            let r = (k.len() / 2) as i64;
            let out = correlate1d(&g, &k, true);
            for y in 0..3 {
                for x in 0..w {
                    let mut sum = 0.0f64;
                    for (j, kv) in k.iter().enumerate() {
                        sum += kv * g.at(y, reflect(x as i64 + j as i64 - r, w)) as f64;
                    }
                    assert_eq!(out.at(y, x), sum as f32, "({y}, {x})");
                }
            }
        }
    }

    #[test]
    fn stripes_are_the_plain_running_median() {
        let g = uneven(70, 90);
        let s = Stripes::of(&g, 48, 4);
        let (hs, k) = (23, 12);
        assert_eq!(s.hs, hs);
        for r in 0..hs as i64 {
            for x in 0..70i64 {
                let mut v = Vec::new();
                for dr in -6..6 {
                    for dx in -1..=1 {
                        v.push(g.at(nearest(r + dr, hs) * 4, nearest(x + dx, 70)));
                    }
                }
                v.sort_by(f32::total_cmp);
                assert_eq!(s.m[r as usize * 70 + x as usize], v[3 * k / 2], "({r}, {x})");
            }
        }
    }

    #[test]
    fn kernels_and_percentiles() {
        let k = gauss_kernel(1.0, 0);
        assert_eq!(k.len(), 9);
        assert!((k.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        // second derivative kernel sums to ~0
        assert!(gauss_kernel(2.0, 2).iter().sum::<f64>().abs() < 1e-3);
        let v: Vec<f32> = (0..101).map(|i| i as f32).collect();
        assert_eq!(percentile(&v, 97.0), 97.0);
        assert!((percentile(&[1.0, 2.0], 50.0) - 1.5).abs() < 1e-6);
        assert_eq!(reflect(-1, 5), 0);
        assert_eq!(reflect(5, 5), 4);
        assert_eq!(median_f32(&mut [3.0, 1.0, 2.0, 4.0]), 2.5);
    }

    #[test]
    fn ridge_skeleton_path() {
        // A bright vertical line 5 px wide, 60 long, in a 40 x 80 image
        let (w, h) = (40, 80);
        let mut g = Gray::new(w, h);
        for y in 10..70 {
            for x in 18..23 {
                g.d[y * w + x] = 10.0;
            }
        }
        let r = sato_bright(&g, &[1.5, 2.0]);
        assert!(r.at(40, 20) > r.at(40, 5));
        let mask: Vec<bool> = g.d.iter().map(|&v| v > 5.0).collect();
        let sk = skeletonize(&mask, w, h);
        let p = longest_path(&sk, w, h);
        assert!(p.len() > 45, "path of {} points", p.len());
        assert!(p.iter().all(|q| (q[1] - 20.0).abs() <= 1.0));
        let (lab, n) = label(&mask, w, h, true);
        let rg = regions(&lab, n, w);
        assert_eq!(rg.len(), 1);
        assert!(rg[0].major > 50.0 && rg[0].minor < 8.0);
        // a ring gets filled
        let mut ring = vec![false; 25];
        for i in [6, 7, 8, 11, 13, 16, 17, 18] {
            ring[i] = true;
        }
        assert!(fill_holes(&ring, 5, 5)[12]);
    }

    #[test]
    fn destripe_removes_columns() {
        let (w, h) = (20, 400);
        let mut g = Gray::new(w, h);
        for y in 0..h {
            for x in 6..9 {
                g.d[y * w + x] = 5.0; // stripe, 3 columns [as wide as the filter]
            }
        }
        let d = destripe(&g, 201, 8);
        assert!(d.at(200, 7).abs() < 1e-6);
    }
}

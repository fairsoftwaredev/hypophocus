//! Guide points: a midline pulled through points set by hand.
//!
//! Where the automatic line leaves the stem [e.g. a faint hook, crossed in
//! a straight line], the user pulls it back onto the stem at one or more
//! points. Between and beside them the line becomes one smooth curve, which
//! meets the rest of the line without a corner. Where it leaves the old
//! line is chosen so that the whole line bends as little as possible and as
//! little as possible is replaced: a corner in the old line is replaced, a
//! good line is kept.
//!
//! Only the line and the points count, not the photo: the app shows the
//! same line while a point is dragged that the analysis uses afterwards.

use super::cuts::{nearest, resample};
use super::detect::{arc_len, Detection};

type P = [f64; 2];

/// Price of the new curve [per mm], against its bending [the square of the
/// curvature in 1/mm, summed up over mm]: higher keeps more of the old line.
///
/// Tried on Sarah's series [lines cut short, re-traced and pulled back
/// through one point] and on made-up faint hooks: below 1 good parts of
/// the line were given up, above 2 the wobble beside the point stayed.
const PER_MM: f64 = 1.0;

/// How far the line may move beside the outermost points [mm]: `MOVE[0]`
/// times as far as the point was pulled, and `MOVE[1]` more [the wobble of
/// a line]. Without it a point on a good line could take the bend out of a
/// tight hook next to it.
const MOVE: [f64; 2] = [1.5, 0.15];
/// Price of each mm beyond that.
const PER_MM_TOO_FAR: f64 = 100.0;

/// A line pulled through guide points.
#[derive(Clone, Debug, PartialEq)]
pub struct Pulled {
    pub line: Vec<P>,
    /// How many points at the start and at the end are those of the old line
    pub head: usize,
    pub tail: usize,
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Pull `line` through `points` [in their order along the line]. `ends`:
/// where the line is cut at its start and its end by hand, if it is; the
/// new line leads there too. A point beyond an end of the line makes it
/// longer. None when there is no point [or no line].
pub fn pull(line: &[P], points: &[P], ends: [Option<P>; 2], ppm: f64) -> Option<Pulled> {
    if line.len() < 2 || points.is_empty() {
        return None;
    }
    // A cut point beside the new line: the line is led through it as well
    let mut led = [None; 2];
    let mut out = solve(line, points, led, ppm);
    for (l, p) in led.iter_mut().zip(ends) {
        *l = p.filter(|&p| nearest(&out.line, p, 0).is_some_and(|(_, d)| d > ppm));
    }
    if led != [None; 2] {
        out = solve(line, points, led, ppm);
    }
    Some(out)
}

/// Pull the midline of `d` through `points` [from the base up, row, col].
/// `bottom`, `top`: its cut points set by hand or carried over, if any.
/// Returns false [`d` unchanged] when there is none.
pub fn apply(
    d: &mut Detection,
    points: &[P],
    bottom: Option<P>,
    top: Option<P>,
    ppm: f64,
) -> bool {
    let old: Vec<P> = d.path.iter().rev().copied().collect();
    let Some(p) = pull(&old, points, [bottom, top], ppm) else {
        return false;
    };
    // The midline runs from the apex down
    let (n, m) = (old.len(), p.line.len());
    let mut path = p.line;
    path.reverse();
    // Where a point of the old line is now
    let now = |i: usize| {
        if i < p.tail {
            i
        } else if i + p.head >= n {
            i + m - n
        } else {
            nearest(&path, d.path[i], 0).map_or(0, |(k, _)| k)
        }
    };
    d.junction = d.junction.map(now);
    d.cotyledons = d.cotyledons.map(now);
    // The new piece has no width and contrast of its own [as re-traced ones]
    for v in [&mut d.width, &mut d.contrast] {
        let mut new = v[..p.tail].to_vec();
        new.resize(m - p.head, f64::NAN);
        new.extend_from_slice(&v[n - p.head..]);
        *v = new;
    }
    d.ext = d.ext.min(p.tail);
    d.path = path;
    d.length = arc_len(&d.path);
    true
}

/// Directions are taken over this length [mm].
const REACH: f64 = 0.25;
/// Points of the new curve, every so many pixels [as re-traced lines].
const STEP: f64 = 2.0;

fn solve(line: &[P], points: &[P], led: [Option<P>; 2], ppm: f64) -> Pulled {
    let n = line.len();
    let mut at = vec![0.0; n]; // along the line [mm]
    for i in 1..n {
        at[i] = at[i - 1] + dist(line[i - 1], line[i]) / ppm;
    }
    // The bending of the line up to each point
    let mut bent = vec![0.0; n];
    for i in 1..n {
        let (a, b) = (back(&at, i), ahead(&at, i));
        let k = if at[i] - at[a] < 0.5 * REACH || at[b] - at[i] < 0.5 * REACH {
            0.0
        } else {
            turn(line[a], line[i], line[b]) / (0.5 * (at[b] - at[a]))
        };
        bent[i] = bent[i - 1] + k * k * (at[i] - at[i - 1]);
    }
    let first = nearest(line, points[0], 0).unwrap().0;
    let at_line = points.iter().map(|&p| nearest(line, p, 0).unwrap().0);
    let last = at_line.fold(first, usize::max);
    // Points beyond an end of the line make it longer: it does not lead back
    // to that end
    let beyond = [led[0].is_none() && first == 0, led[1].is_none() && last == n - 1];
    // How far the old line's points `from..to` are off the new curve beyond
    // what is allowed after pulling it to `p` [mm]
    let too_far = |c: &[P], from: usize, to: usize, p: P| {
        let pulled = nearest(line, p, 0).unwrap().1 / ppm;
        let step = ((0.2 * ppm / STEP) as usize).max(1);
        let off = (from..to).step_by(step).map(|i| nearest(c, line[i], 0).unwrap().1);
        (off.fold(0.0, f64::max) / ppm - MOVE[0] * pulled - MOVE[1]).max(0.0)
    };
    // The curve that leaves the line at `a` and is back on it at `b`, and
    // its price
    let curve = |a: usize, b: usize| {
        let dir = |p: P, q: P| {
            let l = dist(p, q).max(1e-9);
            [(q[0] - p[0]) / l, (q[1] - p[1]) / l]
        };
        let mut nodes = Vec::with_capacity(points.len() + 2);
        if !beyond[0] {
            nodes.push(led[0].unwrap_or(line[a]));
        }
        nodes.extend_from_slice(points);
        if !beyond[1] {
            nodes.push(led[1].unwrap_or(line[b]));
        }
        let (i, j) = (back(&at, a), ahead(&at, b));
        let start = (led[0].is_none() && !beyond[0] && at[a] - at[i] >= 0.5 * REACH).then(|| dir(line[i], line[a]));
        let end = (led[1].is_none() && !beyond[1] && at[j] - at[b] >= 0.5 * REACH).then(|| dir(line[b], line[j]));
        let c = spline(&nodes, start, end);
        let (mut bend, mut len) = (0.0, 0.0);
        for w in c.windows(3) {
            let l = 0.5 * (dist(w[0], w[1]) + dist(w[1], w[2])) / ppm;
            if l > 1e-9 {
                bend += turn(w[0], w[1], w[2]).powi(2) / l;
            }
        }
        for w in c.windows(2) {
            len += dist(w[0], w[1]) / ppm;
        }
        let kept = |led: Option<P>, bent: f64| if led.is_some() { 0.0 } else { bent };
        let mut price = bend + PER_MM * len + kept(led[0], bent[a]) + kept(led[1], bent[n - 1] - bent[b]);
        if led[0].is_none() && !beyond[0] {
            price += PER_MM_TOO_FAR * too_far(&c, a, first, points[0]);
        }
        if led[1].is_none() && !beyond[1] {
            price += PER_MM_TOO_FAR * too_far(&c, last, b, points[points.len() - 1]);
        }
        (price, c)
    };
    // Coarse to fine: every 1 mm along the line, then around the best
    let places = |from: usize, to: usize, every: f64| {
        let mut v = vec![from];
        for i in from + 1..=to {
            if at[i] - at[*v.last().unwrap()] >= every || i == to {
                v.push(i);
            }
        }
        v
    };
    let (mut lo, mut hi) = ((0, first), (last, n - 1));
    let mut best = (f64::INFINITY, first, last);
    for every in [1.0, 0.25, 0.0] {
        for &a in &places(lo.0, lo.1, every) {
            for &b in &places(hi.0, hi.1, every) {
                // Room for a curve at both ends
                let short = |led: Option<P>, i: usize, p: P| led.is_none() && dist(line[i], p) < 0.2 * ppm;
                if (short(led[0], a, points[0]) && a > 0)
                    || (short(led[1], b, points[points.len() - 1]) && b < n - 1)
                {
                    continue;
                }
                let (price, _) = curve(a, b);
                if price < best.0 {
                    best = (price, a, b);
                }
            }
        }
        let around = |i: usize, from: usize, to: usize| {
            let r = every.max(0.25);
            let a = (from..=i).find(|&k| at[i] - at[k] <= r).unwrap_or(i);
            let b = (i..=to).rev().find(|&k| at[k] - at[i] <= r).unwrap_or(i);
            (a, b)
        };
        lo = around(best.1, 0, first);
        hi = around(best.2, last, n - 1);
    }
    let (_, a, b) = best;
    let (_, c) = curve(a, b);
    // Beyond a cut point near the old line, the old line goes on
    let onward = |p: P| nearest(line, p, 0).filter(|(_, d)| *d <= ppm).map(|(i, _)| i);
    let head = match led[0] {
        None => a,
        Some(p) => onward(p).unwrap_or(0),
    };
    let tail = match led[1] {
        None => n - 1 - b,
        Some(p) => onward(p).map_or(0, |i| n - 1 - i),
    };
    let mut out = line[..head].to_vec();
    out.extend(resample(&c, STEP));
    out.extend_from_slice(&line[n - tail..]);
    Pulled { line: out, head, tail }
}

/// The point about `REACH` before `i`, and the one after it.
fn back(at: &[f64], i: usize) -> usize {
    (0..=i).rev().find(|&k| at[i] - at[k] >= REACH).unwrap_or(0)
}
fn ahead(at: &[f64], i: usize) -> usize {
    (i..at.len()).find(|&k| at[k] - at[i] >= REACH).unwrap_or(at.len() - 1)
}

/// Change of direction at `b` on the way from `a` to `c` [rad].
fn turn(a: P, b: P, c: P) -> f64 {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs()
}

/// A smooth curve through `nodes` [cubic spline], with the directions given
/// at its start and end [None: free].
fn spline(nodes: &[P], start: Option<P>, end: Option<P>) -> Vec<P> {
    const PARTS: usize = 16;
    let n = nodes.len();
    // Along the curve: first as straight lines, then by the curve itself
    let mut len: Vec<f64> = nodes.windows(2).map(|w| dist(w[0], w[1]).max(1e-6)).collect();
    let mut out = Vec::new();
    for _ in 0..3 {
        // Slopes at the nodes: the curvature goes on across each of them
        let mut m = vec![[0.0; 2]; n];
        for k in 0..2 {
            let y = |i: usize| nodes[i][k];
            let (mut a, mut b, mut c, mut d) = (vec![0.0; n], vec![1.0; n], vec![0.0; n], vec![0.0; n]);
            match start {
                Some(s) => d[0] = s[k],
                None => (b[0], c[0], d[0]) = (2.0, 1.0, 3.0 * (y(1) - y(0)) / len[0]),
            }
            match end {
                Some(s) => d[n - 1] = s[k],
                None => {
                    (a[n - 1], b[n - 1]) = (1.0, 2.0);
                    d[n - 1] = 3.0 * (y(n - 1) - y(n - 2)) / len[n - 2];
                }
            }
            for i in 1..n - 1 {
                let (h, g) = (1.0 / len[i - 1], 1.0 / len[i]);
                (a[i], b[i], c[i]) = (h, 2.0 * (h + g), g);
                d[i] = 3.0 * ((y(i) - y(i - 1)) * h * h + (y(i + 1) - y(i)) * g * g);
            }
            for i in 1..n {
                let w = a[i] / b[i - 1];
                b[i] -= w * c[i - 1];
                d[i] -= w * d[i - 1];
            }
            m[n - 1][k] = d[n - 1] / b[n - 1];
            for i in (0..n - 1).rev() {
                m[i][k] = (d[i] - c[i] * m[i + 1][k]) / b[i];
            }
        }
        out = vec![nodes[0]];
        for i in 0..n - 1 {
            let mut l = 0.0;
            for j in 1..=PARTS {
                let t = j as f64 / PARTS as f64;
                let (t2, t3) = (t * t, t * t * t);
                let p = [0, 1].map(|k| {
                    (2.0 * t3 - 3.0 * t2 + 1.0) * nodes[i][k]
                        + (t3 - 2.0 * t2 + t) * len[i] * m[i][k]
                        + (3.0 * t2 - 2.0 * t3) * nodes[i + 1][k]
                        + (t3 - t2) * len[i] * m[i + 1][k]
                });
                l += dist(p, out[out.len() - 1]);
                out.push(p);
            }
            len[i] = l.max(1e-6);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PPM: f64 = 30.0;

    /// A stem from the base up that bends to the left like a hook [a
    /// quarter of a circle, 2 mm], then goes on for 1 mm.
    fn hook() -> Vec<P> {
        let r = 2.0 * PPM;
        let mut v: Vec<P> = (0..120).map(|i| [500.0 - 2.0 * i as f64, 300.0]).collect();
        let (y, x) = (260.0, 300.0 - r);
        for i in 0..47 {
            let t = i as f64 / 47.0 * std::f64::consts::FRAC_PI_2;
            v.push([y - r * t.sin(), x + r * t.cos()]);
        }
        v.extend((0..16).map(|i| [y - r, x - 2.0 * i as f64]));
        v
    }

    /// Largest distance between two lines, both ways [mm].
    fn apart(a: &[P], b: &[P]) -> f64 {
        let one = |a: &[P], b: &[P]| {
            let d = a.iter().map(|&p| nearest(b, p, 0).unwrap().1);
            d.fold(0.0, f64::max)
        };
        one(a, b).max(one(b, a)) / PPM
    }

    /// The sharpest corner: change of direction within about 0.5 mm [deg].
    fn corner(v: &[P]) -> f64 {
        let v = resample(v, 2.0);
        let t = (4..v.len() - 4).map(|i| turn(v[i - 4], v[i], v[i + 4]));
        t.fold(0.0, f64::max).to_degrees()
    }

    #[test]
    fn one_point_brings_a_shortcut_back_onto_the_hook() {
        // The line cuts across from below the hook to its tip
        let stem = hook();
        let (from, tip) = (stem[115], *stem.last().unwrap());
        let mut line = stem[..115].to_vec();
        line.extend((0..=50).map(|i| {
            let t = i as f64 / 50.0;
            [0, 1].map(|k| from[k] + t * (tip[k] - from[k]))
        }));
        assert!(apart(&line, &stem) > 0.7 && corner(&line) > 40.0);
        let p = stem[143];
        let new = pull(&line, &[p], [None, None], PPM).unwrap();
        assert!(nearest(&new.line, p, 0).unwrap().1 < 1.0, "through the point");
        assert!(apart(&new.line, &stem) < 0.2, "{}", apart(&new.line, &stem));
        assert!(corner(&new.line) < 25.0, "{}", corner(&new.line));
        // The rest is untouched, the tip where it was
        assert!(new.head > 90);
        assert_eq!(new.line[..new.head], line[..new.head]);
        assert_eq!(new.line.last(), line.last());
        // The same from the other end
        line.reverse();
        let back = pull(&line, &[p], [None, None], PPM).unwrap();
        assert!(apart(&back.line, &new.line) < 0.03);
    }

    #[test]
    fn a_good_line_stays() {
        let stem = hook();
        for k in [30, 100, 143, 170] {
            let new = pull(&stem, &[stem[k]], [None, None], PPM).unwrap();
            assert!(apart(&new.line, &stem) < 0.04, "{k}: {}", apart(&new.line, &stem));
        }
    }

    #[test]
    fn leads_to_the_cut_points() {
        let line: Vec<P> = (0..200).map(|i| [500.0 - 2.0 * i as f64, 300.0]).collect();
        // The top was cut by hand 2 mm beside the line
        let (p, top) = ([250.0, 280.0], [150.0, 240.0]);
        let new = pull(&line, &[p], [None, Some(top)], PPM).unwrap();
        for q in [p, top] {
            assert!(nearest(&new.line, q, 0).unwrap().1 < 1.0);
        }
        assert_eq!(new.line[0], line[0]);
        assert!(pull(&line, &[], [None, None], PPM).is_none());
    }

    #[test]
    fn points_beyond_the_end_make_a_short_line_longer() {
        // Only the lowest 3 mm of a stem found; points up to its tip
        let stem = hook();
        let line = &stem[..45];
        let (far, tip) = (stem[119], stem[stem.len() - 1]);
        assert!(dist(far, line[44]) > 4.5 * PPM);
        let new = pull(line, &[far], [None, None], PPM).unwrap();
        // Ends there: does not lead back to where the old line ended
        assert!(dist(*new.line.last().unwrap(), far) < 1.0);
        assert!(apart(&new.line, &stem[..120]) < 0.05);
        // On to the points after it, and to a cut point set by hand
        let more = [far, stem[143], stem[166]];
        for (points, ends) in [
            ([&more[..], &[tip]].concat(), [None, None]),
            (more.to_vec(), [None, Some(tip)]),
        ] {
            let new = pull(line, &points, ends, PPM).unwrap();
            assert!(apart(&new.line, &stem) < 0.15, "{}", apart(&new.line, &stem));
            assert!(dist(*new.line.last().unwrap(), tip) < 1.0);
        }
        // The same at the base
        let line = &stem[60..];
        let new = pull(line, &[stem[0]], [None, None], PPM).unwrap();
        assert!(apart(&new.line, &stem) < 0.05);
    }

    #[test]
    fn a_point_does_not_take_the_bend_out_of_a_hook() {
        // A tight hook [0.6 mm], and a point on the stem below it
        let r = 0.6 * PPM;
        let mut stem: Vec<P> = (0..150).map(|i| [500.0 - 2.0 * i as f64, 300.0]).collect();
        stem.extend((1..=28).map(|i| {
            let t = i as f64 / 28.0 * std::f64::consts::PI;
            [202.0 - r * t.sin(), 300.0 - r + r * t.cos()]
        }));
        for off in [0.0, 4.0] {
            let p = [215.0, 300.0 + off];
            let new = pull(&stem, &[[320.0, 300.0], p], [None, None], PPM).unwrap();
            assert!(apart(&new.line, &stem) < 0.36, "{off}: {}", apart(&new.line, &stem));
            assert_eq!(new.line.last(), stem.last());
        }
    }
}

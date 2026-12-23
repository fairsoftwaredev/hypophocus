//! The settings screen, shown in place of the photo: every setting of
//! settings.toml that is not in the sidebar, with its name, an input, a
//! short description, and an example [a longer explanation and pictures
//! of what a lower, the default and a higher value do, see figures.rs].
//!
//! The settings are the table [`SECTIONS`]; defaults come from
//! hypophocus itself. Values are read from and written to settings.toml
//! at once, checked as `hypophocus run` checks them, so a value it would
//! not take is never saved.

use crate::app::Experiment;
use crate::figures::{self as fig, Pic};
use crate::look;
use egui::RichText;
use hypophocus::plate::PlateConfig;
use serde_json::Value;
use std::sync::LazyLock;

/// A value of a setting, for the example pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Yes(bool),
    /// The positive side: right [else left]
    Right(bool),
    Range([f64; 2]),
}

impl Val {
    pub fn num(&self) -> f64 {
        match self {
            Val::Num(v) => *v,
            _ => 0.0,
        }
    }
    pub fn yes(&self) -> bool {
        *self == Val::Yes(true)
    }
    pub fn right(&self) -> bool {
        *self == Val::Right(true)
    }
    pub fn range(&self) -> [f64; 2] {
        match self {
            Val::Range(r) => *r,
            _ => [0.0, 1.0],
        }
    }
}

/// How a setting is entered.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// A number: unit, smallest, largest, decimals [0: a whole number]
    Number(&'static str, f64, f64, usize),
    YesNo,
    /// "right" or "left"
    Side,
    /// From ... to ...: unit, smallest, largest, decimals
    Span(&'static str, f64, f64, usize),
    /// The same, or [0, 0]: chosen from the values
    SpanOrAuto(&'static str, f64, f64, usize),
}

/// An example picture: the value it shows and what happens there.
pub struct Case(pub Val, pub &'static str);

pub struct Setting {
    /// Table and key in settings.toml
    pub at: (&'static str, &'static str),
    pub name: &'static str,
    pub kind: Kind,
    /// Under "Advanced"
    pub advanced: bool,
    /// One sentence
    pub text: &'static str,
    /// The longer explanation
    pub more: &'static str,
    /// Used only while these yes/no settings are on
    pub needs: &'static [(&'static str, &'static str)],
    /// Numbers and ranges in rising order; of yes and no the default first
    pub cases: &'static [Case],
    pub draw: fn(&Pic, &Val),
}

pub struct Section {
    pub name: &'static str,
    /// Changing its settings can change which number a seedling gets
    pub renumbers: bool,
    pub settings: &'static [Setting],
}

use Kind::*;
use Val::*;

pub const SECTIONS: &[Section] = &[
    Section {
        name: "Finding the seedlings",
        renumbers: true,
        settings: &[
            Setting {
                at: ("detection", "min_contrast"),
                name: "Least contrast",
                kind: Number("x the typical line", 0.0, 5.0, 2),
                advanced: false,
                text: "How clearly a line must stand out from the background to count as a seedling.",
                more: "Every line is compared with the typical one in the same photo. 0.5 means: at least half as clear. Lower it when faint seedlings are missing, raise it when scratches or shadows get a number.",
                needs: &[],
                cases: &[
                    Case(Num(0.2), "Faint seedlings are found, but so are scratches and shadows."),
                    Case(Num(0.5), "The faint seedling is found, the scratch is not."),
                    Case(Num(0.9), "Only the clearest seedlings are found."),
                ],
                draw: fig::contrast,
            },
            Setting {
                at: ("detection", "ridge_percentile"),
                name: "Line strength",
                kind: Number("%", 50.0, 99.9, 1),
                advanced: false,
                text: "How much a spot must look like a thin bright line to start a seedling there. Higher is stricter.",
                more: "The program first looks for thin bright lines everywhere. At 97, only the 3 % of the photo that look most like a line can start a seedling. Lower it when whole seedlings are missing, raise it when background stripes or dirt are picked up.",
                needs: &[],
                cases: &[
                    Case(Num(90.0), "Background stripes are taken for seedlings."),
                    Case(Num(97.0), "The faint seedling is found, the stripes are not."),
                    Case(Num(99.5), "Faint seedlings are missed."),
                ],
                draw: fig::ridge,
            },
            Setting {
                at: ("detection", "min_length_mm"),
                name: "Shortest seedling",
                kind: Number("mm", 0.0, 100.0, 1),
                advanced: false,
                text: "Lines shorter than this are ignored.",
                more: "Keeps out dirt and pieces of seed coat. Set it below the length of your shortest seedling in the first photo, when they are smallest.",
                needs: &[],
                cases: &[
                    Case(Num(0.5), "Dirt is taken for a seedling."),
                    Case(Num(2.0), "Both seedlings are found, the dirt is not."),
                    Case(Num(8.0), "Short seedlings are ignored."),
                ],
                draw: fig::min_length,
            },
            Setting {
                at: ("detection", "ridge_low_percentile"),
                name: "Line strength along the line",
                kind: Number("%", 0.0, 99.9, 1),
                advanced: true,
                text: "The same measure for the rest of the line, once it has started. At most as high as Line strength.",
                more: "A stem is often fainter in places. This lower limit lets the line go on through them. Lower it when lines break off at faint spots, raise it when lines run on into scratches or a neighbour.",
                needs: &[],
                cases: &[
                    Case(Num(80.0), "The line also takes in a scratch that touches the stem."),
                    Case(Num(93.0), "The line runs through the faint spot."),
                    Case(Num(97.0), "The line breaks off at the faint spot."),
                ],
                draw: fig::ridge_low,
            },
            Setting {
                at: ("detection", "max_width"),
                name: "Widest line",
                kind: Number("x the typical width", 0.1, 20.0, 1),
                advanced: true,
                text: "Lines wider than this are ignored: they are blurred reflections, not seedlings.",
                more: "Compared with the typical width in the same photo. Raise it when thick seedlings are missing, lower it when blurred shadows get a number.",
                needs: &[],
                cases: &[
                    Case(Num(1.1), "A thicker seedling is ignored too."),
                    Case(Num(1.6), "Both seedlings are found, the blurred shadow is not."),
                    Case(Num(3.0), "The blurred shadow is taken for a seedling."),
                ],
                draw: fig::max_width,
            },
            Setting {
                at: ("detection", "border"),
                name: "Margin at the photo's edges",
                kind: Number("of the width", 0.0, 0.45, 2),
                advanced: true,
                text: "Lines this close to the edges of the photo are ignored: they are the rim of the plate.",
                more: "A fraction of the photo's width: 0.03 is 3 %. Raise it when the rim gets a number, lower it when seedlings close to the edge are missing.",
                needs: &[],
                cases: &[
                    Case(Num(0.0), "The rim of the plate is taken for a seedling."),
                    Case(Num(0.03), "The rim is ignored, both seedlings are found."),
                    Case(Num(0.15), "The seedling near the edge is ignored too."),
                ],
                draw: fig::border,
            },
        ],
    },
    Section {
        name: "Following them from photo to photo",
        renumbers: true,
        settings: &[
            Setting {
                at: ("tracking", "guided_search"),
                name: "Look again where one is missing",
                kind: YesNo,
                advanced: false,
                text: "Where a seedling was not found in a photo, or only part of it, look for it along its line in the neighbouring photo.",
                more: "Closes most gaps. A line found this way counts like any other. Where nothing is found either, the app suggests a line for you to check.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "The faint seedling is found in hour 5 too."),
                    Case(Yes(false), "Hour 5 stays a gap."),
                ],
                draw: fig::guided,
            },
            Setting {
                at: ("tracking", "max_shift_px"),
                name: "Largest movement",
                kind: Number("pixels", 1.0, 1000.0, 0),
                advanced: false,
                text: "How far a seedling may move from one photo to the next and still be the same one.",
                more: "The dashed line is where the seedling was in the photo before, the blue area how far it may have moved. Raise it when the plate or camera shifted, or the seedlings bend fast. Keep it below the distance between neighbours.",
                needs: &[],
                cases: &[
                    Case(Num(5.0), "Moved too far: the seedlings are not recognised."),
                    Case(Num(20.0), "Each seedling keeps its number."),
                    Case(Num(60.0), "Neighbours can be mixed up."),
                ],
                draw: fig::max_shift,
            },
            Setting {
                at: ("tracking", "min_frames"),
                name: "Found in at least",
                kind: Number("of the photos", 0.0, 1.0, 2),
                advanced: true,
                text: "A seedling must be found in at least this part of the photos, else it is dropped.",
                more: "0.5 is half of the photos. The example shows three seedlings [rows] in eight photos: found in all, in five, and in one. Counted before the program looks again where one is missing.",
                needs: &[],
                cases: &[
                    Case(Num(0.1), "All are kept, also the one seen only once [often dirt]."),
                    Case(Num(0.5), "The one seen only once is dropped."),
                    Case(Num(0.9), "Only the one found in every photo is kept."),
                ],
                draw: fig::min_frames,
            },
        ],
    },
    Section {
        name: "Where a line starts and ends",
        renumbers: false,
        settings: &[
            Setting {
                at: ("detection", "cut_root"),
                name: "Stop at the root",
                kind: YesNo,
                advanced: false,
                text: "End each line where the hypocotyl meets the root [the seed coat, or where the line gets thinner].",
                more: "Lengths, growth and curvature then cover the hypocotyl only. You can move every cut point by hand in the photo.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "The line ends where the root begins."),
                    Case(Yes(false), "The line runs on along the root: lengths are too long."),
                ],
                draw: fig::cut_root,
            },
            Setting {
                at: ("detection", "cut_cotyledons"),
                name: "Start below the cotyledons",
                kind: YesNo,
                advanced: false,
                text: "Start each line at the top of the hypocotyl, not in the cotyledons.",
                more: "Tip angles and distances are measured from the start of the line, so they are off when it starts in a cotyledon.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "The line starts below the cotyledons."),
                    Case(Yes(false), "The line can run on into a cotyledon."),
                ],
                draw: fig::cut_cotyledons,
            },
            Setting {
                at: ("detection", "carry_corrections"),
                name: "Carry corrections over",
                kind: YesNo,
                advanced: false,
                text: "Use a cut point you corrected in the neighbouring photos too, until the automatic one is right again.",
                more: "Saves correcting the same point in every photo. Carried from photo to photo until the automatic point is within 1 mm. Carried-over points get a cyan ring.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "One correction [hour 23] also fixes hours 21 and 22."),
                    Case(Yes(false), "Only hour 23 is fixed."),
                ],
                draw: fig::carry,
            },
            Setting {
                at: ("detection", "extend_apex"),
                name: "Follow faint, bent tops",
                kind: YesNo,
                advanced: true,
                text: "Follow the line past its end where the top is faint and strongly bent.",
                more: "Off by default: it often runs on into the cotyledons, which makes tip angles and growth less exact.",
                needs: &[],
                cases: &[
                    Case(Yes(false), "The line ends where the bent top gets faint."),
                    Case(Yes(true), "The line follows the bend to the end."),
                ],
                draw: fig::extend_apex,
            },
            Setting {
                at: ("detection", "extend_threshold"),
                name: "Contrast to follow them",
                kind: Number("x the noise", 0.0, 20.0, 1),
                advanced: true,
                text: "How clear a faint top must be to be followed. Higher stops sooner.",
                more: "Raise it when lines run on into the cotyledons or the background, lower it when they stop before the top.",
                needs: &[("detection", "extend_apex")],
                cases: &[
                    Case(Num(0.2), "The line runs on into the cotyledons."),
                    Case(Num(0.7), "The line ends at the cotyledons."),
                    Case(Num(2.0), "The line stops too soon."),
                ],
                draw: fig::extend_threshold,
            },
        ],
    },
    Section {
        name: "Growth",
        renumbers: false,
        settings: &[
            Setting {
                at: ("growth", "regr"),
                name: "Measure growth",
                kind: YesNo,
                advanced: false,
                text: "Measure how fast each part of the hypocotyl grows [velocity and REGR].",
                more: "Follows the fine marks on the stem from photo to photo. Switch it off when only the bending matters: the analysis is faster then.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "Growth along the hypocotyl, from the marks on it."),
                    Case(Yes(false), "No growth tables and graphs."),
                ],
                draw: fig::regr,
            },
            Setting {
                at: ("growth", "window_hours"),
                name: "Time between compared photos",
                kind: Number("hours", 0.01, 1000.0, 1),
                advanced: false,
                text: "How far apart the two photos are that growth is measured from.",
                more: "In a short time the marks hardly move, so the measurement is noisy. Over a long time it is smoother, but changes in between are averaged out. Fast growers use less by themselves. Must be shorter than the whole series.",
                needs: &[("growth", "regr")],
                cases: &[
                    Case(Num(1.0), "Little growth to measure: noisy."),
                    Case(Num(4.0), "Clear, and still in detail."),
                    Case(Num(12.0), "Smooth, but details are lost."),
                ],
                draw: fig::window,
            },
            Setting {
                at: ("growth", "max_mm"),
                name: "Measure down to",
                kind: Number("mm", 0.5, 200.0, 1),
                advanced: true,
                text: "How far down from the apex growth is measured.",
                more: "The growth zone is near the top; further down hardly anything grows. The measured part should reach a bit past the growth zone, so that the curve levels off.",
                needs: &[("growth", "regr")],
                cases: &[
                    Case(Num(4.0), "May end inside the growth zone."),
                    Case(Num(12.0), "The growth zone and some of the part below."),
                    Case(Num(20.0), "Almost the whole hypocotyl."),
                ],
                draw: fig::max_mm,
            },
            Setting {
                at: ("fit", "velocity"),
                name: "Fit a growth curve",
                kind: YesNo,
                advanced: true,
                text: "Lay a smooth curve through the velocity along the hypocotyl.",
                more: "Gives one set of numbers per seedling and group [fits.csv: fastest growth, where it is, how long the growth zone is], so they can be compared.",
                needs: &[("growth", "regr")],
                cases: &[
                    Case(Yes(true), "Measured [blue] and fitted [red]."),
                    Case(Yes(false), "Measured only."),
                ],
                draw: fig::fit_velocity,
            },
            Setting {
                at: ("fit", "apex_fraction"),
                name: "Fitted velocity at the apex, at most",
                kind: Number("x the fastest", 0.0, 1.0, 2),
                advanced: true,
                text: "Makes the fitted growth curve start low at the apex. 1: no limit.",
                more: "Velocity is how fast a spot moves away from the apex, so it is near 0 at the very top. On plates it can only be measured from about 0.7 mm below. A low limit forces the curve down at the top, away from what was measured.",
                needs: &[("fit", "velocity")],
                cases: &[
                    Case(Num(0.1), "The curve [red] is forced to start low."),
                    Case(Num(1.0), "The curve follows what is measured [blue]."),
                ],
                draw: fig::apex_fraction,
            },
        ],
    },
    Section {
        name: "Bending",
        renumbers: false,
        settings: &[
            Setting {
                at: ("bending", "positive"),
                name: "Positive side",
                kind: Side,
                advanced: false,
                text: "Bending to this side of the photo counts as positive, e.g. the side the light comes from.",
                more: "Only changes the sign of tip angles and curvature.",
                needs: &[],
                cases: &[
                    Case(Right(false), "Leaning to the left is positive."),
                    Case(Right(true), "Leaning to the right is positive."),
                ],
                draw: fig::positive,
            },
            Setting {
                at: ("bending", "tip_angle"),
                name: "Measure the tip angle",
                kind: YesNo,
                advanced: false,
                text: "Measure how far the top of the hypocotyl leans away from straight up.",
                more: "Taken from the straight part just below the hook, in every photo. An experiment of a single photo also gets the angle between the tip and the rest of the stem.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "The angle between straight up and the stem."),
                    Case(Yes(false), "No tip angle tables and graphs."),
                ],
                draw: fig::tip_angle,
            },
            Setting {
                at: ("bending", "curvature"),
                name: "Measure the curvature",
                kind: YesNo,
                advanced: false,
                text: "Measure where along the hypocotyl it bends, and how strongly.",
                more: "Gives the curvature maps: hours to the right, distance from the apex down.",
                needs: &[],
                cases: &[
                    Case(Yes(true), "Coloured where the stem bends."),
                    Case(Yes(false), "No curvature maps."),
                ],
                draw: fig::curvature,
            },
            Setting {
                at: ("bending", "skip_mm"),
                name: "Tip angle starts below the apex by",
                kind: Number("mm", 0.0, 50.0, 2),
                advanced: true,
                text: "Leaves out the bent hook at the very top.",
                more: "The blue part is what the tip angle [thin line] is measured from. Raise it when the hook is longer.",
                needs: &[("bending", "tip_angle")],
                cases: &[
                    Case(Num(0.0), "Measures the hook, not the stem."),
                    Case(Num(0.5), "Just below the hook."),
                    Case(Num(3.0), "Far down, where bending comes later."),
                ],
                draw: fig::skip,
            },
            Setting {
                at: ("bending", "length_mm"),
                name: "Tip angle is measured over",
                kind: Number("mm", 0.05, 50.0, 2),
                advanced: true,
                text: "How long the part is that the tip angle is measured from.",
                more: "The blue part in the pictures. Short parts react to every wobble of the line, long ones average the bend away.",
                needs: &[("bending", "tip_angle")],
                cases: &[
                    Case(Num(0.1), "Very short: noisy."),
                    Case(Num(0.5), "The straight part below the hook."),
                    Case(Num(3.0), "Long: bent and straight parts mixed."),
                ],
                draw: fig::length,
            },
            Setting {
                at: ("fit", "tip_angle"),
                name: "Fit a bending curve",
                kind: YesNo,
                advanced: true,
                text: "Lay an S-shaped curve through the tip angle over time.",
                more: "Prism's 4PL curve. Gives bottom, top, EC50 [the hour half of the bending is done], hillslope and R2 for each seedling and group [fits.csv].",
                needs: &[("bending", "tip_angle")],
                cases: &[
                    Case(Yes(true), "Measured [blue] and fitted [red]."),
                    Case(Yes(false), "Measured only."),
                ],
                draw: fig::fit_tip_angle,
            },
            Setting {
                at: ("bending", "smooth_mm"),
                name: "Smooth the curvature along the stem",
                kind: Number("mm", 0.0, 10.0, 2),
                advanced: true,
                text: "Evens out small wobbles of the line. 0: none.",
                more: "The chart shows the curvature along one stem. Too much smoothing also flattens the real bend.",
                needs: &[("bending", "curvature")],
                cases: &[
                    Case(Num(0.0), "Every wobble shows."),
                    Case(Num(0.1), "Smaller wobbles, the bend is clear."),
                    Case(Num(0.5), "The bend itself gets flatter."),
                ],
                draw: fig::smooth_mm,
            },
            Setting {
                at: ("bending", "smooth_frames"),
                name: "Smooth the curvature over photos",
                kind: Number("photos", 1.0, 1000.0, 0),
                advanced: true,
                text: "Average the curvature maps over this many photos. 1: none.",
                more: "Hours run to the right in the map. Averaging makes noisy maps easier to read, but blurs when the bending starts.",
                needs: &[("bending", "curvature")],
                cases: &[
                    Case(Num(1.0), "Each hour as measured."),
                    Case(Num(7.0), "Smoother, but less exact in time."),
                ],
                draw: fig::smooth_frames,
            },
            Setting {
                at: ("bending", "points"),
                name: "Rows in the curvature maps",
                kind: Number("rows", 2.0, 5000.0, 0),
                advanced: true,
                text: "How finely the curvature maps are divided from the apex down.",
                more: "Only the number of rows in the maps and tables. More rows do not add detail, only larger tables.",
                needs: &[("bending", "curvature")],
                cases: &[
                    Case(Num(20.0), "Coarse steps."),
                    Case(Num(200.0), "Fine."),
                    Case(Num(1000.0), "Looks the same, larger tables."),
                ],
                draw: fig::points,
            },
        ],
    },
    Section {
        name: "Graphs and timelapse",
        renumbers: false,
        settings: &[
            Setting {
                at: ("plot", "timelapse"),
                name: "Make timelapses",
                kind: YesNo,
                advanced: false,
                text: "An animated picture [GIF] of every seedling and every group.",
                more: "Saved in results/timelapse/plain. Without them the analysis is faster.",
                needs: &[],
                cases: &[
                    Case(Yes(false), "None."),
                    Case(Yes(true), "One GIF per seedling and per group."),
                ],
                draw: fig::timelapse,
            },
            Setting {
                at: ("plot", "timelapse_midlines"),
                name: "Lines in the timelapses",
                kind: YesNo,
                advanced: false,
                text: "Also make a GIF of each with the measured line and its cut points.",
                more: "Useful to check the analysis. Saved in results/timelapse/midline, beside the plain ones.",
                needs: &[("plot", "timelapse")],
                cases: &[
                    Case(Yes(false), "Only the plain GIF."),
                    Case(Yes(true), "One more with the line and cut points."),
                ],
                draw: fig::timelapse_midlines,
            },
            Setting {
                at: ("plot", "timelapse_curvature"),
                name: "Curvature in the timelapses",
                kind: YesNo,
                advanced: false,
                text: "Also make a GIF of each with a line in the colours of the curvature.",
                more: "Red where it bends to the positive side, blue to the other, white where it is straight. Saved in results/timelapse/curvature, beside the plain ones.",
                needs: &[("plot", "timelapse"), ("bending", "curvature")],
                cases: &[
                    Case(Yes(false), "Only the plain GIF."),
                    Case(Yes(true), "One more, coloured where the stem bends."),
                ],
                draw: fig::timelapse_curvature,
            },
            Setting {
                at: ("plot", "timelapse_curvature_mm"),
                name: "Width of the curvature line",
                kind: Number("mm", 0.05, 2.0, 2),
                advanced: false,
                text: "How wide the coloured line in the curvature timelapses is.",
                more: "Only changes the picture, not the numbers. A stem is about 0.3 to 0.4 mm wide.",
                needs: &[
                    ("plot", "timelapse"),
                    ("bending", "curvature"),
                    ("plot", "timelapse_curvature"),
                ],
                cases: &[
                    Case(Num(0.1), "Most of the stem shows, the colours are small."),
                    Case(Num(0.2), "Clear colours, the edges of the stem still show."),
                    Case(Num(0.35), "Covers the stem: strongest colours."),
                ],
                draw: fig::timelapse_curvature_mm,
            },
            Setting {
                at: ("plot", "timelapse_labels"),
                name: "Labels in the timelapses",
                kind: YesNo,
                advanced: false,
                text: "Write the seedling's number, the hour and the group's name on the timelapses.",
                more: "Switch them off for a talk or a figure where you add your own text.",
                needs: &[("plot", "timelapse")],
                cases: &[
                    Case(Yes(true), "With number and hour."),
                    Case(Yes(false), "Without any text."),
                ],
                draw: fig::timelapse_labels,
            },
            Setting {
                at: ("plot", "regr_range"),
                name: "Colours of the REGR map",
                kind: Span("% per hour", -100.0, 1000.0, 2),
                advanced: false,
                text: "The values shown in the darkest blue and the darkest red.",
                more: "Only changes the picture, not the numbers. Use the same range for all plates you want to compare.",
                needs: &[("growth", "regr")],
                cases: &[
                    Case(Range([0.0, 0.2]), "Most is red: strong and very strong growth look the same."),
                    Case(Range([0.0, 0.6]), "The growth zone stands out."),
                    Case(Range([0.0, 2.0]), "Most is blue: differences are hard to see."),
                ],
                draw: fig::regr_range,
            },
            Setting {
                at: ("plot", "curvature_range"),
                name: "Colours of the curvature",
                kind: Span("deg per mm", -10000.0, 10000.0, 0),
                advanced: true,
                text: "The curvature shown in the strongest colours, in the maps and the timelapses.",
                more: "Only changes the picture, not the numbers. Use the same number below and above 0, so that no bending stays in the middle of the colours.",
                needs: &[("bending", "curvature")],
                cases: &[
                    Case(Range([-20.0, 20.0]), "Even weak bending is in the strongest colour."),
                    Case(Range([-60.0, 60.0]), "Weak and strong bending can be told apart."),
                    Case(Range([-200.0, 200.0]), "Pale: bending is hard to see."),
                ],
                draw: fig::curvature_range,
            },
            Setting {
                at: ("plot", "tip_angle_range"),
                name: "Scale of the tip angle graphs",
                kind: SpanOrAuto("deg", -360.0, 360.0, 0),
                advanced: true,
                text: "The smallest and largest angle on the vertical axis.",
                more: "Chosen from the values, each graph fills its space. A fixed scale makes the graphs of several plates easy to compare.",
                needs: &[("bending", "tip_angle")],
                cases: &[
                    Case(Range([0.0, 0.0]), "The curve fills the graph."),
                    Case(Range([-90.0, 90.0]), "The same scale in every graph."),
                ],
                draw: fig::tip_angle_range,
            },
            Setting {
                at: ("data", "previews"),
                name: "Overview of every photo",
                kind: YesNo,
                advanced: true,
                text: "Also save every photo with the lines and numbers drawn on it.",
                more: "The overview always shows the first and the last photo. This adds one picture per photo in results/plots/previews.",
                needs: &[],
                cases: &[
                    Case(Yes(false), "The first and the last photo."),
                    Case(Yes(true), "Every photo."),
                ],
                draw: fig::previews,
            },
        ],
    },
];

/// Every setting's default.
static DEFAULTS: LazyLock<Value> =
    LazyLock::new(|| serde_json::to_value(PlateConfig::default()).unwrap_or_default());

/// The settings screen while it is open.
#[derive(Default)]
pub struct Screen {
    /// Advanced settings shown with the common ones: those that were not
    /// at their default when the screen was opened [not updated while it is
    /// open, so that no row jumps]
    shown: Vec<(&'static str, &'static str)>,
    /// Asks before restoring the defaults
    confirm: bool,
    /// Why the last change was not saved
    error: Option<String>,
}

fn all() -> impl Iterator<Item = &'static Setting> {
    SECTIONS.iter().flat_map(|s| s.settings)
}

/// The value of a setting in `v` [a whole configuration].
fn get<'a>(v: &'a Value, at: (&str, &str)) -> Option<&'a Value> {
    v.get(at.0)?.get(at.1)
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
        }
        _ => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.0),
            _ => a == b,
        },
    }
}

impl Setting {
    pub fn default(&self) -> &'static Value {
        get(&DEFAULTS, self.at).unwrap_or(&Value::Null)
    }

    /// As shown beside the input.
    fn show(&self, v: &Value) -> String {
        let num = |v: &Value, d: usize| format!("{:.d$}", v.as_f64().unwrap_or(0.0));
        match self.kind {
            Number(_, _, _, d) => num(v, d),
            YesNo => if v.as_bool() == Some(true) { "Yes" } else { "No" }.into(),
            Side => if right(v) { "Right" } else { "Left" }.into(),
            SpanOrAuto(..) if auto(v) => "from the values".into(),
            Span(_, _, _, d) | SpanOrAuto(_, _, _, d) => {
                format!("{} to {}", num(&v[0], d), num(&v[1], d))
            }
        }
    }

    pub fn val(&self, v: &Value) -> Val {
        match self.kind {
            Number(..) => Num(v.as_f64().unwrap_or(0.0)),
            YesNo => Yes(v.as_bool().unwrap_or(false)),
            Side => Right(right(v)),
            Span(..) | SpanOrAuto(..) => Val::Range([
                v[0].as_f64().unwrap_or(0.0),
                v[1].as_f64().unwrap_or(0.0),
            ]),
        }
    }

    /// The example picture closest to `v`.
    pub fn closest(&self, v: Val) -> usize {
        let auto = |v: &Val| *v == Val::Range([0.0, 0.0]);
        let d = |c: &Case| match (c.0, v) {
            (Num(a), Num(b)) => (a - b).abs(),
            (Val::Range(a), Val::Range(b)) => {
                (a[0] - b[0]).abs()
                    + (a[1] - b[1]).abs()
                    + if auto(&c.0) != auto(&v) { 1e6 } else { 0.0 }
            }
            (a, b) => (a != b) as u8 as f64,
        };
        (0..self.cases.len())
            .min_by(|&i, &j| d(&self.cases[i]).total_cmp(&d(&self.cases[j])))
            .unwrap_or(0)
    }

    /// The title of example picture `i`.
    fn title(&self, i: usize) -> String {
        let def = self.val(self.default());
        let c = self.cases[i].0;
        let num = |d: usize, v: f64| format!("{v:.d$}");
        match (self.kind, c) {
            (Number(_, _, _, d), Num(v)) if c == def => format!("Default, {}", num(d, v)),
            (Number(_, _, _, d), Num(v)) => format!(
                "{}, e.g. {}",
                if v < def.num() { "Lower" } else { "Higher" },
                num(d, v)
            ),
            (YesNo, Yes(y)) => {
                let s = if y { "Yes" } else { "No" };
                if c == def { format!("{s} [default]") } else { s.into() }
            }
            (Side, Right(r)) => {
                let s = if r { "Right" } else { "Left" };
                if c == def { format!("{s} [default]") } else { s.into() }
            }
            (SpanOrAuto(..), Val::Range(r)) if r == [0.0, 0.0] => {
                "From the values [default]".into()
            }
            (SpanOrAuto(_, _, _, d), Val::Range(r)) => {
                format!("Fixed, e.g. {} to {}", num(d, r[0]), num(d, r[1]))
            }
            (Span(_, _, _, d), Val::Range(r)) => {
                let s = format!("{} to {}", num(d, r[0]), num(d, r[1]));
                if c == def {
                    format!("Default, {s}")
                } else if r[1] < def.range()[1] {
                    format!("Narrower, e.g. {s}")
                } else {
                    format!("Wider, e.g. {s}")
                }
            }
            _ => String::new(),
        }
    }
}

fn right(v: &Value) -> bool {
    !v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("left"))
}

fn auto(v: &Value) -> bool {
    v[0].as_f64() == Some(0.0) && v[1].as_f64() == Some(0.0)
}

/// Settings not at their default in `config`.
pub fn changed(config: &Value) -> usize {
    all().filter(|s| !at_default(s, config)).count()
}

/// Whether the analysis would now run with other settings than `last`
/// [folders and the name don't matter; nor do settings the last run did not
/// know, from before an update].
pub fn differs(config: &Value, last: &Value) -> bool {
    ["data", "detection", "tracking", "growth", "bending", "fit", "groups", "group_colours", "plot"]
        .into_iter()
        .filter_map(|t| Some((t, last.get(t)?, config.get(t)?)))
        .any(|(t, old, new)| match (old.as_object(), new.as_object()) {
            (Some(o), Some(n)) if t.starts_with("group") => {
                // Names of the user's own; their order counts
                o.len() != n.len()
                    || o.iter().zip(n).any(|((a, x), (b, y))| a != b || !same(x, y))
            }
            (Some(o), Some(n)) => o.iter().any(|(k, x)| {
                !matches!(k.as_str(), "images" | "output")
                    && n.get(k).is_some_and(|y| !same(x, y))
            }),
            _ => false,
        })
}

fn at_default(s: &Setting, config: &Value) -> bool {
    get(config, s.at).is_none_or(|v| same(v, s.default()))
}

/// The value of setting `s` in the last run, where it was another one.
fn last_value<'a>(s: &Setting, config: &Value, last: Option<&'a Value>) -> Option<&'a Value> {
    let old = get(last?, s.at)?;
    (!same(old, get(config, s.at)?)).then_some(old)
}

/// How many settings of the screen differ from those of the last run.
pub fn since_last_run(config: &Value, last: Option<&Value>) -> usize {
    all().filter(|s| last_value(s, config, last).is_some()).count()
}

impl Screen {
    pub fn new(config: &Value) -> Screen {
        Screen {
            shown: all()
                .filter(|s| s.advanced && !at_default(s, config))
                .map(|s| s.at)
                .collect(),
            ..Default::default()
        }
    }
}

/// How far that reaches past the texts on either side.
const PAD: f32 = 8.0;
/// Widths of a row's name and input.
const NAME: f32 = 260.0;
const INPUT: f32 = 330.0;
/// Size of notes and captions.
const NOTE: f32 = 11.5;
/// Widest the settings get.
const WIDTH: f32 = 860.0;

/// What to save: settings and their new values.
type Changes = Vec<((&'static str, &'static str), Value)>;

/// The settings screen, while it is open.
pub fn show(ui: &mut egui::Ui, e: &mut Experiment) {
    let Some(mut screen) = e.settings_screen.take() else {
        return;
    };
    look::clear_widgets(ui);
    let mut close = false;
    let mut changes: Changes = Vec::new();
    top_bar(ui, e, &mut screen, &mut close, &mut changes);
    egui::Frame::NONE
        .inner_margin(egui::Margin { left: 12, right: 12, top: 10, bottom: 8 })
        .show(ui, |ui| {
            let Some(config) = &e.config else {
                ui.colored_label(look::error(ui), "The settings file can't be read:");
                if let Some(err) = &e.settings_error {
                    ui.colored_label(look::error(ui), err);
                }
                return;
            };
            if let Some(err) = &screen.error {
                ui.colored_label(look::error(ui), format!("Not saved: {err}"));
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                // Room for the highlight of a row
                egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 0)).show(ui, |ui| {
                    ui.set_max_width(WIDTH.min(ui.available_width() - 12.0));
                    for s in SECTIONS {
                        section(ui, e, config, &screen, s, &mut changes);
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new(format!("Saved in {}", e.toml.display())).size(NOTE));
                    ui.add_space(16.0);
                });
            });
        });
    if !changes.is_empty() {
        screen.error = e.save_values(&changes).err().map(|x| format!("{x:#}"));
    }
    if !close {
        e.settings_screen = Some(screen);
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    e: &Experiment,
    screen: &mut Screen,
    close: &mut bool,
    changes: &mut Changes,
) {
    let config = e.config.as_ref();
    let n = config.map_or(0, changed);
    let since = config.map_or(0, |c| since_last_run(c, e.last_run.as_ref()));
    egui::Frame::NONE
        .fill(look::bar(ui))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(20.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    *close |= ui.button("Back to the photos (Esc)").clicked();
                    if screen.confirm && !e.running() {
                        if ui.button("Cancel").clicked() {
                            screen.confirm = false;
                        }
                        if ui.button("Restore").clicked() {
                            screen.confirm = false;
                            if let Some(c) = config {
                                changes.extend(
                                    all()
                                        .filter(|s| !at_default(s, c))
                                        .map(|s| (s.at, s.default().clone())),
                                );
                            }
                        }
                        ui.colored_label(
                            look::ask(ui),
                            format!("Set {n} changed setting{} back?", if n == 1 { "" } else { "s" }),
                        );
                    } else if ui
                        .add_enabled(
                            n > 0 && !e.running(),
                            egui::Button::new("Restore default settings"),
                        )
                        .on_hover_text("Every setting on this screen. Scale, hours, seedlings and groups stay.")
                        .on_disabled_hover_text(if e.running() {
                            "Wait until the analysis has finished"
                        } else {
                            "Every setting has its default already"
                        })
                        .clicked()
                    {
                        screen.confirm = true;
                    }
                    // In the room left, shortened where it is too long
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let title = RichText::new(format!("Settings of {}", e.name))
                            .size(16.0)
                            .color(look::strong(ui));
                        ui.add(egui::Label::new(title).truncate());
                    });
                });
            });
            if since > 0 && !e.running() {
                ui.colored_label(
                    look::hint(ui),
                    format!(
                        "{since} setting{} changed since the last analysis: re-run it to use {}.",
                        if since == 1 { "" } else { "s" },
                        if since == 1 { "it" } else { "them" },
                    ),
                );
            }
        });
}

fn section(
    ui: &mut egui::Ui,
    e: &Experiment,
    config: &Value,
    screen: &Screen,
    s: &Section,
    changes: &mut Changes,
) {
    ui.add_space(6.0);
    ui.heading(RichText::new(s.name).color(look::strong(ui)));
    if s.renumbers {
        // Groups and corrections go by number
        let touched = s
            .settings
            .iter()
            .any(|x| last_value(x, config, e.last_run.as_ref()).is_some());
        let by_number = e.picked != Default::default() || !e.corrections.corrections.is_empty();
        let c = if touched && by_number { look::warn(ui) } else { look::dim(ui) };
        ui.label(
            RichText::new("These can change which number a seedling gets. After a re-run, check that your groups, selection and corrected cut points still belong to the right seedlings.")
                .size(NOTE)
                .color(c),
        );
    }
    let common = |x: &&Setting| !x.advanced || screen.shown.contains(&x.at);
    for x in s.settings.iter().filter(common) {
        row(ui, e, config, x, changes);
    }
    let more: Vec<&Setting> = s.settings.iter().filter(|x| !common(x)).collect();
    if !more.is_empty() {
        ui.separator();
        // Those changed since the screen was opened
        let n = more.iter().filter(|x| !at_default(x, config)).count();
        let title = if n > 0 {
            RichText::new(format!("Advanced [{n} not at the default]")).color(look::own(ui))
        } else {
            RichText::new("Advanced")
        };
        egui::CollapsingHeader::new(title)
            .id_salt(("advanced", s.name))
            .show(ui, |ui| {
                for x in more {
                    row(ui, e, config, x, changes);
                }
            });
    }
    ui.add_space(8.0);
}

fn row(ui: &mut egui::Ui, e: &Experiment, config: &Value, s: &Setting, changes: &mut Changes) {
    let Some(now) = get(config, s.at) else { return };
    ui.separator();
    // Not at its default: highlighted [drawn once the height is known]
    let own = (!at_default(s, config)).then(|| (ui.painter().add(egui::Shape::Noop), ui.cursor().min));
    // Not used while another setting is off
    let off = s.needs.iter().copied().find(|n| {
        get(config, *n).and_then(Value::as_bool) == Some(false)
    });
    let enabled = !e.running() && off.is_none();
    let left = ui.available_width();
    // Narrow windows: the input below the name
    let wide = left > NAME + INPUT + 120.0;
    let part = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
        ui.allocate_ui_with_layout(
            egui::vec2(if wide { w } else { left }, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                if wide {
                    ui.set_min_width(w);
                }
                add(ui)
            },
        );
    };
    let layout = if wide {
        egui::Layout::left_to_right(egui::Align::Center)
    } else {
        egui::Layout::top_down(egui::Align::Min)
    };
    ui.allocate_ui_with_layout(egui::vec2(left, 22.0), layout, |ui| {
        let mut label = egui::Id::NULL;
        part(ui, NAME, &mut |ui| {
            let c = if off.is_some() { look::dim(ui) } else { look::strong(ui) };
            label = ui.label(RichText::new(s.name).color(c)).id;
        });
        part(ui, INPUT, &mut |ui| {
            if let Some(v) = input(ui, e, config, s, now, enabled, label) {
                if !same(&v, now) {
                    changes.push((s.at, v));
                }
            }
        });
        part(ui, 60.0, &mut |ui| {
            let d = s.default();
            ui.label(RichText::new(format!("default {}", s.show(d))).color(look::dim(ui)));
            if !same(now, d) {
                let r = ui.add_enabled(!e.running(), egui::Button::new("Reset").small());
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Reset {}", s.name))
                });
                if r.clicked() {
                    changes.push((s.at, d.clone()));
                }
            }
        });
    });
    ui.label(RichText::new(s.text).color(look::dim(ui)));
    if let Some(other) = off.and_then(|n| all().find(|x| x.at == n)) {
        ui.label(RichText::new(format!("Not used: \"{}\" is off.", other.name)).size(NOTE));
    }
    if let Some(old) = last_value(s, config, e.last_run.as_ref()) {
        ui.label(
            RichText::new(format!("Changed since the last analysis [was {}].", s.show(old)))
                .size(NOTE)
                .color(look::hint(ui)),
        );
    }
    let r = egui::CollapsingHeader::new("Example")
        .id_salt(("example", s.at))
        .show(ui, |ui| example(ui, s, now));
    r.header_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Example: {}", s.name))
    });
    if let Some((at, min)) = own {
        let rect = egui::Rect::from_min_max(
            min - egui::vec2(PAD, 2.0),
            egui::pos2(min.x + left + PAD, ui.min_rect().bottom() + 2.0),
        );
        let bar = rect.with_max_x(rect.left() + 3.0);
        ui.painter().set(
            at,
            egui::Shape::Vec(vec![
                egui::Shape::rect_filled(rect, 0.0, look::own_fill(ui)),
                egui::Shape::rect_filled(bar, 0.0, look::own(ui)),
            ]),
        );
    }
}

/// The input of a setting; its new value, when changed.
fn input(
    ui: &mut egui::Ui,
    e: &Experiment,
    config: &Value,
    s: &Setting,
    now: &Value,
    enabled: bool,
    label: egui::Id,
) -> Option<Value> {
    let number = |ui: &mut egui::Ui, v: f64, lo: f64, hi: f64, d: usize| -> Option<f64> {
        let mut x = v;
        // Fine enough to drag, however large the number is
        let speed = (v.abs() * 0.01).max(10f64.powi(-(d as i32)) * 0.25);
        let r = ui
            .add_enabled(
                enabled,
                egui::DragValue::new(&mut x)
                    .speed(speed)
                    .range(lo..=hi.max(lo))
                    // A value already outside stays until it is changed
                    .clamp_existing_to_range(false)
                    .fixed_decimals(d)
                    // Not saved digit by digit
                    .update_while_editing(false),
            )
            .labelled_by(label);
        let k = 10f64.powi(d as i32);
        r.changed().then(|| ((x * k).round() / k).clamp(lo, hi.max(lo)))
    };
    let choice = |ui: &mut egui::Ui, options: [(&str, bool); 2]| -> Option<usize> {
        let mut picked = None;
        for (i, (text, on)) in options.into_iter().enumerate() {
            let r = ui.add_enabled(enabled, egui::RadioButton::new(on, text));
            let name = format!("{}: {text}", s.name);
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, name.as_str())
            });
            if r.clicked() {
                picked = Some(i);
            }
            ui.add_space(10.0);
        }
        picked
    };
    let float = |v: f64| Value::from(v);
    let range = |ui: &mut egui::Ui, unit: &str, lo: f64, hi: f64, d: usize| -> Option<Value> {
        let [a, b] = s.val(now).range();
        // The upper end stays above the lower one
        let step = 10f64.powi(-(d as i32));
        let x = number(ui, a, lo, b - step, d);
        ui.label("to");
        let y = number(ui, b, a + step, hi, d);
        ui.colored_label(look::dim(ui), unit);
        (x.is_some() || y.is_some()).then(|| {
            Value::from(vec![float(x.unwrap_or(a)), float(y.unwrap_or(b))])
        })
    };
    match s.kind {
        Number(unit, mut lo, mut hi, d) => {
            // Limits that depend on something else
            let other = |k: &str| get(config, ("detection", k)).and_then(Value::as_f64);
            match s.at.1 {
                "ridge_percentile" => lo = other("ridge_low_percentile").unwrap_or(lo).max(lo),
                "ridge_low_percentile" => hi = other("ridge_percentile").unwrap_or(hi).min(hi),
                // Shorter than the series
                "window_hours" if e.frames.len() > 2 => {
                    hi = (e.frames.len() - 1) as f64 * e.settings.hours_per_frame;
                }
                _ => {}
            }
            let v = number(ui, now.as_f64().unwrap_or(0.0), lo, hi, d);
            ui.colored_label(look::dim(ui), unit);
            // Whole numbers only where hypophocus wants them [counts]
            v.map(|v| {
                if s.default().is_u64() {
                    Value::from(v as u64)
                } else {
                    float(v)
                }
            })
        }
        YesNo => {
            let y = now.as_bool() == Some(true);
            choice(ui, [("Yes", y), ("No", !y)]).map(|i| Value::from(i == 0))
        }
        Side => {
            let r = right(now);
            choice(ui, [("Left", !r), ("Right", r)])
                .map(|i| Value::from(if i == 0 { "left" } else { "right" }))
        }
        Span(unit, lo, hi, d) => range(ui, unit, lo, hi, d),
        SpanOrAuto(unit, lo, hi, d) => {
            let a = auto(now);
            match choice(ui, [("From the values", a), ("Fixed", !a)]) {
                Some(0) => Some(Value::from(vec![0.0, 0.0])),
                Some(_) if a => {
                    // As in the example
                    let r = s.cases.iter().map(|c| c.0.range()).find(|r| r[0] < r[1])?;
                    Some(Value::from(r.to_vec()))
                }
                _ if !a => range(ui, unit, lo, hi, d),
                _ => None,
            }
        }
    }
}

/// The longer explanation and the pictures side by side, the one closest
/// to the value set framed.
fn example(ui: &mut egui::Ui, s: &Setting, now: &Value) {
    ui.label(s.more);
    ui.add_space(6.0);
    let v = s.val(now);
    let near = s.closest(v);
    let gap = 16.0;
    // As wide as if there were three
    let w = ((ui.available_width() - 2.0 * gap) / 3.0).clamp(120.0, fig::SIZE.x);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, c) in s.cases.iter().enumerate() {
            ui.vertical(|ui| {
                ui.set_width(w);
                let (rect, r) = ui.allocate_exact_size(
                    egui::vec2(w, w * fig::SIZE.y / fig::SIZE.x),
                    egui::Sense::hover(),
                );
                let title = s.title(i);
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Image, true, format!("{title}: {}", c.1))
                });
                if ui.is_rect_visible(rect) {
                    (s.draw)(&Pic::new(ui.painter(), rect.shrink(2.0), i == near), &c.0);
                }
                ui.label(RichText::new(title).color(look::strong(ui)));
                ui.label(RichText::new(c.1).size(NOTE).color(look::dim(ui)));
                if i == near {
                    let t = if c.0 == v {
                        "Your setting".to_string()
                    } else {
                        format!("Closest to yours [{}]", s.show(now))
                    };
                    ui.label(RichText::new(t).size(NOTE).color(look::hint(ui)));
                }
            });
        }
    });
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings in the sidebar, or not for the window.
    const ELSEWHERE: [(&str, &str); 7] = [
        ("data", "images"),
        ("data", "extension"),
        ("data", "output"),
        ("data", "hours_per_frame"),
        ("data", "select"),
        ("data", "exclude"),
        ("detection", "pix_per_mm"),
    ];

    /// A setting added to hypophocus must get a place on the screen.
    #[test]
    fn every_setting_is_somewhere() {
        let mut missing = Vec::new();
        for t in ["data", "detection", "tracking", "growth", "bending", "fit", "plot"] {
            for k in DEFAULTS[t].as_object().unwrap().keys() {
                let on = all().any(|s| s.at == (t, k.as_str()));
                if on == ELSEWHERE.contains(&(t, k.as_str())) {
                    missing.push(format!("{t}.{k}"));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        for s in all() {
            assert!(!s.default().is_null(), "{:?} is no setting", s.at);
            assert_eq!(all().filter(|x| x.at == s.at).count(), 1);
        }
    }

    #[test]
    fn examples_fit_their_settings() {
        for s in all() {
            let n = s.name;
            let d = s.val(s.default());
            let i = s.closest(d);
            assert_eq!(s.cases[i].0, d, "{n}: no picture of the default");
            assert!((2..=3).contains(&s.cases.len()), "{n}");
            match s.kind {
                Number(_, lo, hi, _) => {
                    let v: Vec<f64> = s.cases.iter().map(|c| c.0.num()).collect();
                    assert!(v.windows(2).all(|w| w[0] < w[1]), "{n}: {v:?}");
                    assert!(v.iter().all(|v| (lo..=hi).contains(v)), "{n}: {v:?}");
                }
                YesNo => assert_eq!(i, 0, "{n}: the default first"),
                _ => {}
            }
            for &o in s.needs {
                assert!(all().any(|x| x.at == o && matches!(x.kind, YesNo)), "{n}");
            }
            let texts = [n, s.text, s.more].into_iter().chain(s.cases.iter().map(|c| c.1));
            for t in texts {
                assert!(t.is_ascii(), "{n}: not plain ASCII: {t}");
            }
        }
    }

    #[test]
    fn the_closest_picture_is_framed() {
        let s = |k| all().find(|s| s.at.1 == k).unwrap();
        let c = s("min_contrast");
        assert_eq!([0.0, 0.3, 0.45, 0.5, 0.65, 0.8, 4.0].map(|v| c.closest(Num(v))), [0, 0, 1, 1, 1, 2, 2]);
        let t = s("tip_angle_range");
        assert_eq!(t.closest(Val::Range([0.0, 0.0])), 0);
        assert_eq!(t.closest(Val::Range([0.0, 10.0])), 1);
    }
}

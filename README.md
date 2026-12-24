# HypoPhocus: a hypocotyl phototropism assay on whole plates

HypoPhocus analyses photos of a whole plate with many seedlings, taken
over time [e.g. one photo per hour]. It finds each hypocotyl as a bright
thin line, numbers the seedlings, follows them through the frames and
measures:

- **velocity and REGR along the hypocotyl** [KymoRod-like]: marks on the
  hypocotyl are matched between frames `window_hours` apart, which gives how
  fast each point moves away from the apex; the slope of that velocity is the
  relative elemental growth rate [REGR, % / h]. The measurement adapts to
  each seedling: fast growers are compared over fewer hours and searched
  further, and its steadiness is judged relative to its speed, so slow and
  fast growers [e.g. long thin and short wide seedlings] work with the same
  settings. Each midline starts below the cotyledons [where the stem,
  otherwise about equally thick, widens quickly into them] and ends at the
  root-shoot junction [the seed coat, or where the line gets thinner], so
  only the hypocotyl is measured;
- **tip angle and curvature** over time;
- **fitted curves** for each seedling and each group of seedlings [e.g. a
  genotype]: HypoQuantyl's growth curve through the velocity, and a
  sigmoid through the tip angle.

It is one program, written in Rust: no MATLAB, no Python, no trained models.

## Download

The ready-made app is on the
[Releases page](https://github.com/fairsoftwaredev/hypophocus/releases):
under the newest version, *Assets*, take

- **Mac** with Apple silicon [M1 and later]: `HypoPhocus-...-mac-apple-silicon.dmg`
- **Windows**: `HypoPhocus-...-windows.zip`
- **Linux** [x86-64]: `HypoPhocus-...-linux.tar.gz`

Nothing needs to be installed. The app is not registered with Apple or
Microsoft, so the first start needs one extra step [each download has a
"Read me first.txt"]:

- **Mac:** open the .dmg and drag HypoPhocus into Applications [no
  permission? any folder of yours works too]. Double-click it; macOS says
  it cannot check the app: click *Done*. Then System Settings > Privacy &
  Security, scroll down, *Open Anyway*. [macOS 14 and older: right-click
  the app, *Open*, *Open*.]
- **Windows:** right-click the ZIP, *Extract All...*, then double-click
  `HypoPhocus.exe`. If Windows says "Windows protected your PC": *More
  info*, *Run anyway*.

On computers managed by an IT department, these steps may need IT to
allow HypoPhocus.

The downloads are built by GitHub [`.github/workflows/downloads.yml`]
when a version tag is pushed, e.g. `git tag v0.1.2 && git push origin
v0.1.2` [the version in Cargo.toml and gui/Cargo.toml]. That makes a
*draft* release; check it and press *Publish*. Publishing it also
publishes both crates to crates.io [by Trusted Publishing: set up once
per crate on crates.io, Settings > Trusted Publishing, repository
`fairsoftwaredev/hypophocus`, workflow `downloads.yml`].

## Building

To build it yourself instead [on any system], install Rust once from
<https://rustup.rs>:

- **Mac and Linux:** run the command shown there in a terminal [on a Mac:
  the Terminal app].
- **Windows:** download and run `rustup-init.exe` from there; it offers
  to install the Visual Studio C++ build tools Rust needs. Say yes.

Then, in the folder of this repository:

```bash
cargo build --release
```

This builds two programs: `target/release/hypophocus-app` [the app, see
below] and `target/release/hypophocus` [the command line]. To call
`hypophocus` from any folder:

```bash
cargo install --path .
```

## The app (hypophocus-app)

Start it with `target/release/hypophocus-app` [double-click it in Finder,
or type the path in Terminal].

1. **Experiments** [top of the sidebar]: type a name, press *Create* and
   choose the folder with the photos. Everything of the experiment is
   saved in that photo folder:

   ```
   photo folder
   ├── configuration    settings.toml [settings and the experiment's name],
   │                    cut_corrections.json, cuts.json, midlines.json
   └── results
       ├── raw_data     every table [CSV] and results.json
       ├── plots        overview, growth, REGR map, tip angle, curvature,
       │   │            group figures
       │   └── fits     a figure per seedling with its fits
       └── timelapse    the GIFs: plain, midline, curvature
   ```

   So the whole photo folder can be copied or shared: *Open experiment...*
   and its photo folder adds it to the list [e.g. one from a colleague,
   or after moving it]. The app only remembers which experiments were
   opened [`Documents/HypoPhocus/experiments.toml`]; one that is not
   found any more is marked so and can be taken off the list.

   *Appearance* at the top of the sidebar makes the app light or dark, or
   lets it follow the system [the default; dark where the system does not
   say]. It is saved in the same file, for all experiments. The photo is
   always shown on dark.

   *Memory* beside it: while an experiment is open, the app keeps its
   photos in the computer's memory [RAM], so running the analysis again
   after a correction takes about a third of the time. The number is how
   much memory the photos may use [1 GB unless you change it, enough for
   about 35 photos of 12 megapixels; the app needs some more for itself].
   Below it you see whether that is enough for all photos of your
   experiment, and how much suits your computer [up to a quarter of its
   memory]. If it is not enough, the analysis takes longer, but the
   results are always the same. It is saved for this computer, not in
   the experiment.
2. Set the scale [pixels per mm] and the hours between photos. They are
   saved in `configuration/settings.toml` at once; its other settings [and
   comments] stay as they are.

   *All settings...* below them shows every other setting in place of the
   photo: its name, an input, what it does, and its default. *Example*
   opens a longer explanation with drawings of what a lower, the default
   and a higher value do [exaggerated, to make the effect clear]; the
   blue frame marks the one closest to your value. The less common ones
   are under *Advanced*, unless they are not at their default.
   - A change is saved at once, and marked in blue until the analysis was
     re-run with it.
   - A setting that is not at its default is highlighted in purple.
   - *Reset* sets one setting back, *Restore default settings* all of
     this screen. Scale, hours, seedlings, groups and their colours stay.
   - The settings for finding and following the seedlings can change
     which number a seedling gets: check your groups, selection and
     corrected cut points after the re-run.
   - *Back to the photos* or Esc closes the screen.
3. **Run analysis** [the blue button at the bottom]. *Show results*
   below it opens the results folder.
4. **Correct the cut points**: drag a dot to where the hypocotyl really
   starts [root-shoot junction] or ends [below the cotyledons]. White dots
   were set automatically [also where the line just ends, because the
   cotyledons or the root-shoot junction were not recognised], cyan ones
   are yours. Right-click a cyan dot
   [or point at it and press Delete] to undo it.
   - *How to correct...* in the sidebar opens a window with every
     correction step by step, in pictures. It is a window of its own, in
     front of the app: drag it off the photo, or onto a second screen, and
     go on working. It closes with the app.
   - **Line too short?** Drag its top dot to the tip, however far it is. A
     dashed line shows that it is not connected yet; the next run follows
     the stem to it. Where that goes a wrong way, pull the line onto the
     stem [next point] and run again.
   - **Line beside the stem?** Grab the line itself and pull it onto the
     stem. A cyan diamond [a *guide point*] marks the spot; the line now
     passes through it as a smooth curve, and is drawn while you pull just
     as it will be analysed. It counts for this photo only. Often one is
     enough; pull at another spot for a second one. Drag a diamond to move
     it, right-click it [or Delete] to remove it.
   - ← → previous/next photo, at the same zoom and image area;
   - ↑ ↓ previous/next seedling, Esc for none;
   - scroll wheel or two-finger swipe to move [in the direction set in
     your system settings], Shift + scroll or a side scroll wheel [e.g.
     Logitech MX Master] to move sideways;
   - Ctrl/Cmd + scroll, or pinch, to zoom; *Fit* shows the whole plate;
   - the *Log* at the bottom of the sidebar says what the analysis did;
     *Copy log* copies all of it, or mark a part and press Ctrl/Cmd + C;
   - hold Space and drag to move the photo [a drag without Space only
     moves a dot or a line];
   - while a dot is dragged, a magnifier beside the pointer shows the
     spot with a crosshair; zoomed in, a small map of the whole photo in
     the bottom right corner marks the part shown.
   - **Suggested lines** [dashed orange, numbered like `29 ?`]: where a
     seedling was not found in a photo, not even by the guided search,
     its line from a neighbouring photo is placed where it fits best.
     Select it, or just point at it [also while another seedling is
     selected], for a box with the choices.
     It is left out of the analysis until you check it: *Accept* it,
     drag a dot to fix it [then it counts too], or *Ignore* it [no data
     point for that seedling and hour; it stays as a faint grey dashed
     line, and *Use it again* brings it back]. *Undo* takes an accepted
     one back. The sidebar lists the open ones [seedling and hour];
     *Next suggestion* or the N key jumps to the next one. A seedling
     left out [*Leave out*, or not among *Only these*] has nothing to
     check: its suggested line is drawn faint and not listed.

   Corrections are saved in `configuration/cut_corrections.json` as you go [see
   below]; press *Re-run analysis* to use them. Should that file be damaged,
   the app says so and keeps it as `cut_corrections.unreadable.json` when
   you start new ones.

   Quickest way, shown as a tip above *Re-run analysis*: correct the cut
   points in the **last photo** first and re-run: the corrections are
   carried back through the earlier photos. Then check the **first
   photo**, correct what is wrong there and re-run again: every photo in
   between gets a point mixed from both. Then only the photos where that
   is still off need a look.
5. **Seedlings and groups** [in the sidebar, under the settings]: seedling
   numbers as in the photo, separated by commas [e.g. `3, 4, 15`; spaces
   don't matter]. *Only these* [empty: all] and *Leave out* pick the
   seedlings; *Add group* makes a named group [e.g. one per genotype].
   A field is saved to `settings.toml` [`select`, `exclude`, `[groups]`] when
   you press Enter or click elsewhere; press *Re-run analysis* to use it.
   - A number typed twice is counted once.
   - A seedling can be in one group only, and a seedling in a group can't
     also be left out: either is not saved, and the analysis waits until
     it is fixed. So does a number with no seedling, and a group whose
     result files would have the same names as another's [e.g. `WT 1` and
     `WT/1`, or names that differ only in capitals].
   - In the photo each group has the colour of its curves in the graphs;
     red: analysed, in no group; grey: left out.
   - The coloured square before a group's name picks its colour: one of
     seven colours that colour-blind readers can tell apart, or any other
     [a square of shades, a strip of hues, or a code like `#0072B2`]. It
     is saved in `settings.toml` [`[group_colours]`] when the menu closes,
     and used in the photo, the graphs and the timelapse alike.
   - Tab goes through the sidebar from top to bottom, *Re-run analysis*
     and *Show results* last.
6. **Worth a look** [in the sidebar after a run, if there is anything; also
   in the log and as `to_check` in `raw_data/results.json`]: seedlings
   that may be missing because their line is too faint, with their place in
   the photo, and seedlings whose tip angle jumps from one photo to the
   next, usually because of a wrong line or top cut. Nothing is changed or
   left out because of it.

The photos are taken in the order of their names, with numbers by value:
`img_2` comes before `img_10`. Hidden files [names that begin with a dot,
e.g. the `._` files a Mac leaves on USB sticks] are skipped. Photos that
span less than `growth.window_hours` have their bending analysed, but no
growth.

## Running from the command line

In the photo folder:

```bash
hypophocus init    # configuration/settings.toml with every setting and its default
# edit it: [detection] pix_per_mm = the image scale
hypophocus run configuration/settings.toml
```

This gives the same folders as the app [see above]. Relative paths in
`settings.toml` are relative to the file: `images = ".."` is the photo
folder, `output = "../results"` the results folder. Corrections,
`cuts.json` and `midlines.json` are always next to `settings.toml`. A
24-frame series of 3727 x 3062 photos takes about 30 s on 4 cores.

The scale [`pix_per_mm`] matters for every number in mm: measure it on a
ruler in the photos [the test series has none; 30 is an estimate].

## Only one photo

An experiment can also be a single photo, e.g. the last one, when only the
final bending matters. Put it in a folder of its own and run it like any
other experiment. Without other photos there is no growth and nothing over
time; you get

- `plots/bending.png`: a dot per seedling [with its number], a column per
  group, the mean and its standard error. The bending is the angle between
  the tip and the rest of the stem: the direction most of the stem has,
  whatever its bent top and its base do. So neither the seedling nor the
  photo has to stand straight;
- `plots/curvature.png`: how strongly the stem bends at each distance from
  the apex, a line per group;
- `raw_data/bending_per_seedling.csv` and `raw_data/bending_groups.csv`: the
  numbers behind them; for each seedling also the directions of tip and stem
  from upright. `raw_data/tip_angle.csv` has the tip angle from upright, as
  in a series.

Check the cut points at the cotyledons before using the numbers: with
nothing to compare, they are missed more often than in a series. Each photo
of a 24-photo series analysed alone gave the same tip angle as in the series
[to 1 degree] for 79 % of the seedlings, and one more than 10 degrees off
for 13 %, mostly where the cotyledons were not found. Drag the end of the
line to just below the cotyledons there, as in any experiment.

## Picking seedlings and groups

1. Run once with `select`, `exclude` and `groups` empty. `overview.png`
   shows the first and last frame with every seedling found and its
   number: red is analysed, orange has its growth [velocity, REGR] left out
   automatically [the reason is in `seedlings.csv`, where its use is
   "bending only"] but its tip angle and curvature are still analysed,
   brown is a fragment [a line under half as long as the plate's typical
   seedling], left out of everything, and grey is left out by `select` /
   `exclude`. Once there are groups, every seedling in one has its group's
   colour [named below the photos], and red is analysed, in no group. A
   seedling not found in that frame is drawn dashed, with its midline from
   the nearest frame it was found in, so every number shows in both.
   Where the detection missed a seedling in a photo, it is looked for
   again along its line in the neighbouring photo
   [`tracking.guided_search`]; a line found so is drawn and analysed like
   any other [`guided` in cuts.json, `frames_guided` in seedlings.csv].
   A line the detection found only in part [e.g. only the upper part of
   the stem, where the lower part runs next to the seed coat] is completed
   the same way, from a photo where the seedling's line is whole.
   Where even that finds nothing, the app suggests a line to check [see
   *Suggested lines* above; `suggestion` in cuts.json].
2. Then pick seedlings by number and run again:
   - `select = [3, 4, 5, 7, 15, 45]`: only these;
   - `exclude = [12, 30]`: all but these;
   - groups, e.g. one per genotype on the plate:

     ```toml
     [groups]
     Col-0 = [3, 4, 5, 7]
     phot1 = [15, 45, 46]

     [group_colours]           # optional; else blue, orange, green, ...
     phot1 = "#CC79A7"
     ```

   Seedlings picked with `select` or in a group are analysed even when
   they would be left out automatically. Seedlings in no group are
   analysed as usual [and get their own fits].

The numbers stay the same as long as the images and the `[detection]` and
`[tracking]` settings stay the same: rows from the top, left to right in a
row.

## Correcting the cut points by hand

Each midline is cut twice: at the top below the cotyledons, and at the
bottom at the root-shoot junction. In `overview.png` [and `previews/`] a
white dot marks a cut point found automatically, a cyan dot one
corrected by hand [with a white ring where the automatic one was], and a
cyan ring one carried over from a correction in a neighbouring photo.
`cuts.json` lists every cut point of every seedling and frame.

Corrections go into `cut_corrections.json` next to `settings.toml` [set by
the app, or by hand]:

```json
{
  "version": 1,
  "corrections": [
    { "image": "DSC_0079", "seedling": 14, "cut": "top", "x": 1313.2, "y": 974.0 },
    { "image": "DSC_0079", "seedling": 14, "cut": "bottom", "x": 1361.7, "y": 1356.8 }
  ]
}
```

- `image` is the photo's name without extension, `seedling` its number in
  `overview.png`, `cut` `top` or `bottom`, and `x`, `y` a point in the
  full-size photo [pixels, as in `cuts.json`].
- The next `hypophocus run` finds the file by itself and cuts that frame's
  midline at its point nearest to `x`, `y`. Corrections apply even with
  `cut_root` / `cut_cotyledons` off.
- **Carried over to the neighbouring photos** [`carry_corrections`, on by
  default]: HypoPhocus follows each corrected point photo by photo. In each
  photo the point moves onto that photo's midline when it is within 1 mm;
  otherwise the line is re-traced to it, starting where the stem starts
  on the way [so going back in time the point shrinks back with the
  seedling]. Following stops where the seedling wasn't found or no stem
  leads to the point.
  - Before a seedling's first and after its last correction [per end],
    the point is followed outwards until a photo where the automatic cut
    is within 1 mm of it again: from there the automatic cut is right.
  - Between two corrections every photo gets a point, mixed from the
    point followed forwards from the earlier correction and the one
    followed back from the later one, by how near the photo is to each
    [a quarter of the way: 3/4 of the earlier one]. Mixed along the stem,
    not straight across the photo: where the stem bends between the two
    [e.g. the hook opening], the point moves along the bend. So the cut
    moves smoothly from one correction to the other.
  - `cuts.json` marks these points `carried`, with the [nearer] photo they
    come `from`. Where one is wrong, correct it in that photo: that
    correction is then used instead.
- A point more than 1 mm off the detected midline [e.g. where the line stopped
  at a bend but the stem goes on to the cotyledons] re-traces the line:
  HypoPhocus follows the stem from the point to the line, through bright and
  dark line-like pixels, and uses that instead of the line beyond where
  they meet. Length, tip angle, curvature and growth are then measured on
  the re-traced line. `cuts.json` marks such points `retraced`. Check the
  result in `previews/`: across faint or crossing parts it can take a
  wrong way.
  With guide points beyond the end of the line it follows the stem by way
  of them. The app shows a dashed cyan line to such a point until the next
  run.
- A point more than 5 mm from that seedling's midline and on the midline of
  another seedling is ignored with a warning [then changed settings have
  probably renumbered the seedlings].
- `guides` holds the guide points: points of the photo the midline is
  pulled through, e.g.
  `{ "image": "DSC_0073", "seedling": 3, "x": 448.5, "y": 175.5 }`; several
  of the same photo and seedling are listed from the base up. Around them
  the line becomes one smooth curve, joined to the rest of the midline
  where the whole line bends least; beside the points it moves about as far
  as they were pulled at most. A point beyond the end of a line that is too
  short makes it longer. The photo itself is not looked at again [only on
  the way to a cut point off the line]. A guide point changes
  only its own photo [it is not carried over], and is ignored with a
  warning when it is on another seedling [as above]. `cuts.json` keeps the
  line as it was before as `unguided`.
- `suggestions` holds what you decided about suggested lines, e.g.
  `{ "image": "DSC_0071", "seedling": 29, "decision": "accept" }` [or
  `"ignore"`]. A suggested line with a corrected point counts without
  one. `clear-cuts` without `--cut` deletes these decisions and the guide
  points too.
- `hypophocus run` only reads the file and never overwrites it.
- To delete corrections:

  ```bash
  hypophocus clear-cuts settings.toml                                       # all
  hypophocus clear-cuts settings.toml --image DSC_0079                      # one photo
  hypophocus clear-cuts settings.toml --seedling 14                         # one seedling, every photo
  hypophocus clear-cuts settings.toml --image DSC_0079 --seedling 14 --cut top   # one point
  ```

## The fitted curves

- **Growth curve** [HypoQuantyl's], through the velocity v [mm / h] at
  distance x [mm] from the apex:
  `v(x) = vmax (1 + exp(-k (x - x0)))^(-1/n)`. vmax is the velocity below
  the growth zone; the slope of the curve is the REGR. Reported: vmax, k,
  x0, n, the largest REGR and where it is, the end of the growth zone
  [where v reaches 95 % of vmax], R².
- **Bending curve**, through the tip angle [degrees] over time t [hours]:
  a sigmoid, reported as GraphPad Prism's four-parameter logistic with X
  in hours, `angle(t) = bottom + (top - bottom) / (1 + 10^((EC50 - t) *
  hillslope))`. Reported: bottom [angle before the bending], hillslope
  [per hour], top [angle after it], EC50 [time of half the bending,
  hours], R², and from these the amplitude [top - bottom], the steepest
  bending rate [degrees / h] and the time from 10 % to 90 % of the
  bending [hours]. Fitted as freely as in Prism: EC50 may lie outside
  the recorded hours, and a seedling that does not bend gets a fit all
  the same, with a poor R².

Each analysed seedling gets both fits [`fits.csv`, and a figure per
seedling in `fits/` to check them]. Each group gets a fit through its mean
curve, and the mean and standard error of its seedlings' fits
[`groups.csv`, `group_<name>.png`], and all groups side by side in
`groups_overlay.png`.

Two things to know:

- The velocity is measured from about 0.7 mm below the detected tip [the
  matching needs a window around each point]. HypoQuantyl held the fitted
  velocity at the apex near 0; on these photos that forces the curve down
  where nothing is measured and fits worse, so by default there is no such
  limit [`fit.apex_fraction = 1`]. The REGR peak is reported within the
  measured distances; when it sits at the first one [0.67 mm], the growth
  zone starts closer to the apex than can be measured.
- Where EC50 lies outside the recorded hours [the bending had begun
  before the first photo, or goes on after the last], only part of the
  sigmoid is seen: R² can be high while bottom or top is extrapolated far
  beyond the data [up to +-360 degrees]. `ec50_in_recording` in
  `fits.csv` marks this: 1 where EC50 lies within the hours fitted, 0
  where it does not [in `groups.csv`: the share of the group's seedlings
  with 1]. Check it, and R², before using the parameters.

## The cut-offs

All are settings in `settings.toml`; in the app they are under *All
settings...*, with drawings of what they do [the scale is in the sidebar]:

| setting | default | what it does |
|---|---|---|
| `detection.pix_per_mm` | 30 | image scale; measure it on a ruler |
| `detection.ridge_percentile` | 97 | a line must be this bright [ridge filter, percentile of the image] somewhere |
| `detection.ridge_low_percentile` | 93 | ...and this bright everywhere along it |
| `detection.min_contrast` | 0.5 | least contrast, x the median of all lines |
| `detection.max_width` | 1.6 | wider is a blurred ghost, x the median width |
| `detection.border` | 0.03 | lines this close to the image edges are the plate rim [fraction of the width] |
| `detection.min_length_mm` | 2 | shortest hypocotyl |
| `detection.extend_apex` | false | follow faint, bent tops past the apex |
| `detection.extend_threshold` | 0.7 | how faint the top may be [higher stops sooner] |
| `detection.cut_root` | true | end each midline at the root-shoot junction [seed coat, or where the line gets thinner] |
| `detection.cut_cotyledons` | true | start each midline below the cotyledons |
| `detection.carry_corrections` | true | carry each cut correction over to the neighbouring photos, until the automatic cut agrees again |
| `tracking.max_shift_px` | 20 | largest move of a midline between frames |
| `tracking.min_frames` | 0.5 | a seedling must be found in this fraction of the frames |
| `tracking.guided_search` | true | where a seedling was not found in a photo, or only part of it, look for it again along its midline in the neighbouring photo |
| `growth.window_hours` | 4 | time between the frames compared [at most: fast growers use less, see `seedlings.csv`] |
| `growth.max_mm` | 12 | how far down from the apex |
| `fit.apex_fraction` | 1 | largest fitted velocity at the apex, x vmax [1: no limit] |
| `plot.timelapse` | false | write `timelapse/plain/`: an animated GIF per seedling and group |
| `plot.timelapse_midlines` | false | with `plot.timelapse`, also write `timelapse/midline/`: the same with the analysed midline and cut points |
| `plot.timelapse_curvature` | false | with `plot.timelapse`, also write `timelapse/curvature/`: the same with the curvature as a coloured line along the stem [needs `bending.curvature`] |
| `plot.timelapse_curvature_mm` | 0.2 | width of that line [mm; a stem is about 0.3 to 0.4 mm wide] |
| `plot.timelapse_labels` | true | write the seedling number, hour and group name on them |

A seedling's growth [velocity, REGR] is left out automatically when it has
too few frames, too few matched marks, no growth at the base, or an
unsteady velocity. These concern only the growth measurement: its tip angle
and curvature are still analysed.

`extend_apex` is off because, on the test series, it often ran on into the
cotyledons: tip angles and REGR got noisier. Strongly bent tops [~90°] are
then cut at the bend.

## Bending

- **Tip angle**: the direction of the straight part below the apical hook,
  from `skip_mm` [0.5] to `skip_mm + length_mm` [1.0] mm along the midline
  from the apex, in degrees from straight up; positive when the hypocotyl
  leans to the `positive` side of the image [`"left"`, the default, or
  `"right"`: set it to the side of the light]. `tip_angle_relative.csv` is the bending since
  each seedling's first frame.
- **Curvature**: how fast the direction turns along the midline, in
  degrees per mm, at each distance from the apex and in each frame;
  positive when, going up towards the apex, the hypocotyl turns to the
  `positive` side. The hook shows as a strong curvature at the top.

## Output

All tables are CSV [comma-separated, a dot for decimals; NaN: no value].
Excel with German settings expects semicolons and decimal commas, so a
double-click puts each row in one cell: use Excel's text import instead
[Data > From Text/CSV; on a Mac File > Import], with comma as separator
and dot as decimal separator.

Folders: `configuration/` is the folder of `settings.toml`; `raw_data/`,
`plots/` [with `fits/`] and `timelapse/` are in the results folder
[`data.output`]. A run replaces the results of the last one and deletes
what that one wrote and it did not write again, e.g. the files of a group
renamed since. Your own files in the folder stay, and so do results you
have changed.

The standard error [sem] needs at least two seedlings: for one it is
`NaN`, in the tables and as no band in the figures.

| file | content |
|---|---|
| `plots/overview.png` | first and last frame, numbered midlines [in the colours of the groups] and cut points |
| `plots/previews/` | every frame with its midlines [`previews = true`] |
| `raw_data/seedlings.csv` | number, group, used or not and why, frames found, apex position, hours between the frames compared for its growth, frames found by the guided search, where its tip angle jumps [by more than 30 degrees from one photo to the next, and per hour, or in one photo only]: usually a line or a top cut to check |
| `raw_data/lengths.csv` | midline length [mm] per seedling and frame |
| `raw_data/velocity.csv`, `raw_data/regr.csv`, `plots/growth.png` | velocity [mm / h] and REGR [% / h] against the distance from the apex: mean, sem, n, each seedling |
| `raw_data/regr_map.csv`, `plots/regr_map.png` | mean REGR over time and distance |
| `raw_data/regr_map_<group>.csv`, `plots/regr_map_groups.png` | the same per group; the figure has a map per group on one colour scale |
| `raw_data/bending_per_seedling.csv`, `raw_data/bending_groups.csv` | only with a single photo: bending of each seedling [tip against the rest of the stem]; per group: mean, sem, standard deviation, n |
| `raw_data/tip_angle.csv`, `raw_data/tip_angle_relative.csv`, `plots/tip_angle.png` | tip angle per frame: mean, sem, n, each seedling |
| `raw_data/curvature.csv`, `raw_data/curvature_sem.csv`, `plots/curvature.png` | mean curvature over distance and time |
| `raw_data/curvature_<group>.csv`, `raw_data/curvature_<group>_sem.csv`, `plots/curvature_groups.png` | the same per group; the figure has a map per group on one colour scale |
| `raw_data/fits.csv` | the fitted parameters of each analysed seedling |
| `raw_data/velocity_fit.csv`, `raw_data/regr_fit.csv`, `raw_data/tip_angle_fit.csv` | the fitted curves of each seedling and group |
| `plots/fits/seedling_<n>.png` | each seedling's velocity and tip angle with its fits |
| `raw_data/groups.csv` | per group: the fit of its mean curve, and the mean and sem of its seedlings' fits; `seedlings_n`: seedlings in the group, `growth_n` and `bending_n`: how many of them are behind these numbers |
| `raw_data/groups_velocity.csv`, `raw_data/groups_regr.csv`, `raw_data/groups_tip_angle.csv` | per group: mean, sem, n and fit |
| `plots/group_<name>.png` | per group: velocity, REGR and tip angle with the fits |
| `plots/groups_overlay.png` | all groups together: mean +- standard error of velocity, REGR and tip angle, each group in its colour [`[group_colours]`] |
| `raw_data/results.json` | the settings and every number above |
| `configuration/midlines.json` | every seedling's midline per frame [x, y pixels, base to apex] |
| `configuration/cuts.json` | every cut point per seedling and frame [x, y pixels]: automatic or corrected, and where the automatic one is; and the whole detected midline before cutting. Also the photos and corrections the run used: the app compares them to know whether a new run is needed |
| `configuration/cut_corrections.json` | your corrections [never written by `hypophocus run`; see above] |
| `timelapse/plain/seedling_<n>.gif`, `timelapse/plain/group_<name>.gif` | an animated GIF of each seedling [and each group, up to 3 seedlings a row] over all photos: the plants, with seedling number and hour [`plot.timelapse_labels`]. `plot.timelapse = true` turns the timelapses on [a few seconds longer runs and 1 MB per seedling and kind; the curvature of a large group 5 to 10 MB] |
| `timelapse/midline/` | the same with the analysed midline, in its group's colour, and the cut points [`plot.timelapse_midlines = true`] |
| `timelapse/curvature/` | the same with the midline in the colours of the curvature: red where it turns to the positive side going up, blue to the other, white where it is straight, `plot.curvature_range` being the strongest colours. Each photo as measured [`bending.smooth_frames` is for the maps only]. With labels, the scale is beside it [`plot.timelapse_curvature = true`] |

## Development

```bash
cargo test --release
```

Rules for the app [`gui/`]:

- **Key names follow the computer:** any text that names a modifier key
  takes it from `gui/src/platform.rs` [`COMMAND`: Cmd on a Mac, Ctrl on
  Windows and Linux; `ALT`: Option on a Mac, Alt elsewhere; `DELETE`].
  Never write "Ctrl", "Cmd", "Alt" or "Option" into a text directly.
- **Plain ASCII text only** for now: the bundled font has no arrows or
  other symbols, and they show as empty boxes.
- The screenshot test [`gui/tests/screens.rs`, ignored by default] also
  checks the mouse and keyboard controls; see the top of that file for
  how to run it.

## Origin

HypoPhocus grew out of a Rust port of [HypoQuantyl](https://github.com/jbustamante35/hypoquantyl)
by Julian Bustamante [MIT license, see LICENSE], which measures growth
kinematics from images of single seedlings. The growth curve and the REGR
follow HypoQuantyl's. The port of the original MATLAB pipeline is on the
[`rust` branch of softwaremanufaktur/hypoquantyl](https://github.com/softwaremanufaktur/hypoquantyl/tree/rust);
from there the analysis of whole plates became a program of its own, this
one.

HypoQuantyl was used in: [Separate sites of action for cry1 and phot1
blue-light receptors in the Arabidopsis hypocotyl](https://www.cell.com/current-biology/fulltext/S0960-9822(24)01562-8),
Current Biology [2024].

HypoPhocus is under the MIT license as well [`LICENSE`]. The ready-made
downloads have a folder *Licenses* with it and with the licenses of the
open-source building blocks and fonts in the app
[`packaging/licenses/`].

# Planned work

Ideas agreed on for later, and what is built of them so far.

## GUI for checking and correcting a run

**First version built** [`hypophocus-app`, in `gui/`; `cargo build
--release` builds it with `hypophocus`]:
- An *Experiments* list: a new experiment gets its own folder [name with
  spaces as `_`] with a `settings.toml` and a `results` folder. The user then
  chooses the photo folder, the scale and the hours between photos
  [saved to `settings.toml`, comments kept].
- The photo viewer with cut correction, arrow-key browsing, and the
  seedling number, photo name and hour always shown [all as described
  below].
- *Run analysis* pinned at the bottom of the sidebar as the main button,
  with *Show results* [opens the results folder] below it. A notice says
  when the corrections have changed since the last run.
- A minimap of the whole photo in the bottom right corner while zoomed in
  [display only], and a magnifier with a crosshair beside the pointer
  while a cut point is dragged [instead of a keyboard shortcut overlay].
- Timelapse GIFs per seedling and group [up to 3 a row], off by
  default [`plot.timelapse`; a few seconds longer runs]: the plants only, labels on
  [`timelapse_labels`]; the same with the midline and cut points
  [`timelapse_midlines`] and with the curvature as a coloured line
  [`timelapse_curvature`] in folders of their own, both off. If that turns out annoyingly
  slow, move them to a button in the app.

- *Seedlings and groups* in the sidebar [the first draft below], saved on
  Enter or leaving a field; a seedling in two groups, both in a group and
  left out, or a number with no seedling is not saved and the run waits
  until it is fixed [changed from the draft: a second group was a warning
  first]. Seedlings are coloured by group in the photo right away.
- Group colours picked in the sidebar [seven colour-blind-safe ones or
  any other], saved in `settings.toml` [`[group_colours]`] and used in the
  photo, `group_<name>.png`, `groups_overlay.png` and the timelapse.
  Tab goes through the sidebar from top to bottom.
- Everything of an experiment is saved in its photo folder:
  `configuration/` [settings.toml with the experiment's name, corrections,
  cuts.json, midlines.json] and `results/` [`raw_data/`, `plots/` with
  `fits/`, `timelapse/`], so a photo folder can be shared as a whole.
  *Open experiment...* adds one to the app's list. Experiments made the
  old way [a folder in Documents/HypoQuantyl] are not listed any more.
- Settings screen [*All settings...*, in place of the photo] instead of
  editing settings.toml: each setting with an input, its default, a
  *Reset*, and an example with drawings in the style of the app icon
  [lower / default / higher; the one closest to the value set is framed].
  Less common ones under *Advanced*; what changed since the last run is
  marked; *Restore default settings* for all of them at once. A setting
  added to `hypophocus` needs an entry in `gui/src/settings.rs` [a test
  checks it].
- Light, dark or like the system [*Appearance* in the sidebar, saved in
  experiments.toml]; colours in `gui/src/look.rs`, and a test checks the
  contrast of every text in both. The photo stays on dark.
- Renamed HypoPhocus, in a repository of its own: the command line is
  `hypophocus`, the app `hypophocus-app`. The app keeps its list in
  Documents/HypoPhocus.

- Ready-made downloads, so nobody has to install Rust or type commands:
  a version tag makes GitHub build a DMG for Apple silicon Macs, a ZIP
  with HypoPhocus.exe and a Linux tar.gz, on a draft release. With the
  app icon [Sarah's pick, gui/assets/icon.svg]. Pressing *Publish* on the
  release also publishes both crates [Trusted Publishing]. First: 0.1.2.
- Windows: the app's folder is in the Documents folder the system names,
  so it follows a Documents folder moved to OneDrive [a list already in
  %USERPROFILE%\Documents\HypoPhocus is not carried over].

**Later:**
- Signing: a Developer ID from Apple [99 USD a year] plus notarisation,
  and a Windows code-signing certificate, so the app opens without the
  extra first-start step and IT departments allow it more easily.
- Intel Macs, an AppImage for Linux, if anyone asks.

After a run, the user opens the result in a GUI, corrects it by hand, and
`hypophocus run` re-runs the analysis with those corrections. Everything the GUI
changes must also be saved to a file, so a corrected run can be repeated
without the GUI.

**Framework:** [egui](https://github.com/emilk/egui) [with `eframe` for the
window], so the GUI is written in Rust like the rest of HypoPhocus and can call the
analysis code directly.

- **Why egui:** it's the most widely used Rust GUI framework (about 10 times
  the downloads of Slint, the most used one at v1 or higher). The screens
  are plain Rust code with no extra markup language. Zooming, panning and
  dragging points on an image are simple to build. `egui_kittest` can test
  the GUI and take screenshots without a screen.
- **Considered:** Slint [at v1, but layouts in its own language, and a
  licence to check]; GPUI [from the Zed editor, still at 0.3].
- **Caveat:** egui is below 1.0 and a new release can change its API. Pin
  the version and upgrade on purpose.

The GUI should let the user:

- **Move the cut points.** Drag the detected transitions along each midline
  and re-run with them:
  - stem to cotyledons (the top cut);
  - root to shoot (the bottom cut).
- **Browse the frames quickly while correcting.** The user zooms in on one
  seedling, drags the detected point into place, then presses the right
  arrow key: the next photo appears at the same zoom and position, ready for
  the next correction. The left arrow key does the same for the previous
  photo. The view stays on the same image area: it does not follow the
  seedling.
- **Switch seedlings with the up and down arrow keys.** Up and down jump to
  the next and previous seedling in the same photo. The zoom level stays,
  and the view moves to centre on the new seedling.
- **Always show where you are** while correcting: the seedling number, the
  photo name and the hour, e.g. "seedling 14, DSC_0079, hour 23".
- **Include and exclude seedlings** in a sidebar, as in common web apps.
  Today this is `select` and `exclude` in `settings.toml`.
- **Build groups** in the same sidebar: put seedlings into named groups,
  e.g. one per genotype. Today this is `[groups]` in `settings.toml`.
- **Sidebar, first draft: plain input fields.**
  - Per group, one field for the name and one for the seedling numbers,
    separated by commas, e.g. `1,4,5,23 ,26`. Spaces are ignored.
  - A number entered twice is counted once, and the user is told about the
    duplicate.
  - A seedling belongs to at most one group. If a number is entered in a
    second group, that is an error: not saved, and the run waits until it
    is fixed [first drafted as a warning, keeping it in the first group].
  - The include and exclude fields work the same way: comma-separated
    numbers, spaces ignored, duplicates counted once with a notice.
  - The sidebar does not list the seedlings. The user reads the numbers
    off the image, where every seedling is labelled.
  - Selecting seedlings by clicking in the image is not part of the first
    draft.
- **Colour the seedlings by group,** so each group is easy to follow. The
  colours are the same as in the plots (`groups_overlay.png`), so a group
  looks the same in the GUI and in the graphs.

Done as the first step: every run writes the cut points to `cuts.json`
(automatic and corrected), and reads corrections from
`cut_corrections.json`, which it never overwrites; `hypophocus clear-cuts` deletes
all of them, those of one photo, or a single one. The GUI edits that file
and `select`, `exclude` and `[groups]` in `settings.toml`, then runs `hypophocus run`.
`cuts.json` also holds each frame's whole detected midline before cutting,
so the GUI can show where a point can be dragged to. A correction 1 to 5 mm
off the line re-traces the midline along the stem to it (first version;
tested on five bent tops of Sarah's series).

Open for the re-tracing:
- A correction changes only its own photo, so a bent top corrected in one
  photo jumped against its uncorrected neighbours. First decided to correct
  every photo; then changed: corrections are now carried over to the
  neighbouring photos, photo by photo, until the automatic cut comes
  within 1 mm again (`carry_corrections`, first try); between two
  corrections every photo gets a mix of the points followed from both,
  so the cut moves smoothly instead of jumping halfway. Mixed along the
  stem [the line re-traced to the outer point]: a straight mix across the
  photo fell next to a bending hook and snapped back to the stem tip
  (seedling 30, corrections at hours 2, 7 and 23). On Sarah's series a
  carried point can end about 1 mm past the cotyledons where a faint dark
  streak in the agar looks like a stem (seedlings 28 and 30, hours 4 to 6);
  a correction in that photo fixes it.
- Where the hook is only a dark band between two faint edges, the
  re-traced line cut across the agar and met the detected line with a
  corner [seedling 21 of Sarah's series: 40 to 73 degrees in most photos
  from hour 10 on]. Done: *guide points*, the user pulls the line onto the
  stem [src/plate/guide.rs].
- **Smooth curve by itself where the line has a corner** [tried, for
  later]: where a re-traced line has a corner of more than 40 degrees, fit
  one smooth curve from the cut point to the stem to the photo [two edges
  with a darker middle, or bright throughout, less its bending], without
  any click. Found out so far:
  - It corrected 12 of 15 photos of that seedling; tip angle steps from
    hour to hour fell from 9.1 to 4.0 degrees. Hour 17 went wrong.
  - Only where there is a corner: on stems that are clearly visible the
    curve is less exact than the line as it is. Used also where it only
    "fits the photo better", it made 37 of 1853 re-traced lines clearly
    worse and 7 better; with the corner rule alone 4 and 3.
  - Comparing with the photos before and after does not help: it mended
    hour 17, but on made-up faint hooks it broke 59 good lines for 53
    mended ones.
- On stems that show as two bright edges it can hop between the edges
  (a small step, about 0.3 mm, on Sarah's seedling 25).

## Other open items

- **Code review findings** [gone through again on 0.1.9]:
  - Done: no lost work [damaged corrections or list of experiments are
    kept and told about, files are never half-written, undo with a dot in
    the photo's name, corrections made during a run, lines after photos
    were added or removed, a second run on the same files, *Delete every
    correction?* moving to another experiment, a crashed run].
  - Done: no silent surprises [photos in the order of the numbers in
    their names, colliding group names refused, old result files deleted,
    no SEM for one seedling, lines left out as too faint and sudden tip
    angle jumps listed under *Worth a look*, 2 to 4 photos, hidden Mac
    files skipped].
  - Next: run the tests on GitHub automatically.
  - Last, for Sarah to compare before and after, as numbers change: one
    short line ends every curvature map; growth too low while a stem
    bends; short bent stems dropped as horizontal; other camera scales;
    REGR in the first mm.
- **Single photo, cotyledons** [follow-up]: with one photo the cotyledons
  are missed more often than in a series [about 8 of 49 seedlings in each
  photo of Sarah's plate], and 13 % of the tip angles are more than 10
  degrees off until the cut is set by hand. Point out in the app which
  seedlings have no cotyledon cut.
- **Seedlings missing in some photos:** first see how far a guided
  search goes before anything is drawn by hand. Agreed so far:
  - Tracking fixed: a seedling no longer loses its line to a track far
    away [two pairs beyond max_shift_px won over one close pair; a twin
    track then took turns with it]. Sarah's series: seedling 54 is found
    in 24 photos instead of 17, 21 in 24 instead of 23; numbers unchanged.
  - Guided search done [`tracking.guided_search`, on by default; see
    src/plate/guided.rs]: where a seedling is missing, it is looked for
    again along its line in the photo after [backwards; forwards from the
    photo before only where it is not known later or the search backwards
    stopped]. The line is lengthened at the apex by 1 mm and at the base
    to the seedling's usual length, shifted onto the stem, cut back by
    contrast, and kept only where it runs along a stem. Contrast is
    measured against each photo's own level [Sarah lightened the photos
    from hour 1 on, so hour 0 is darker]. Sarah's series: 40 of 42 gaps
    filled, all 7 cases [22, 40 twice, 48, 51, 55, 56]; the 2 left are
    fragments.
  - Lines found that way are drawn and analysed like detected ones, not
    highlighted [Sarah: it doesn't help, they count the same]; the user
    corrects them like any other. Recorded only in the files: `guided`
    in cuts.json, `frames_guided` in seedlings.csv. No copied or invented
    positions: a missing hour stays a gap [the analysis already works
    with gaps].
  - Lines found only in part completed [same option]: a line shorter
    than 60 % of the seedling's usual one is searched for again from a
    neighbouring photo where it is whole, and replaced when the result
    is at least 1 mm longer and runs along it. Ends the search only goes
    a little past [under 1.5 mm] stay where the detection put them [it
    may run past the apex into the agar]. A completed line stops 0.5 mm
    before another seedling's line [40 ran on along its root onto 53's
    apex and, step by step, down 53's stem]. Not caused by the stripes: the
    stems are clearly visible there, the detection breaks at a faint spot
    or next to the seed coat. Sarah's series: 11 lines completed, 40 in
    hours 16 to 23 [6.5 mm before, 18 now], 51 in hours 0 to 3 [6.8 mm,
    now 14.7 to 15.8], 45 in hour 1 [5.2 mm, now 14.5].
  - Suggested lines done: where the guided search finds nothing [29 in
    hour 15, 52 in hour 5 in Sarah's series], the neighbouring photo's
    line is placed where it fits best, drawn dashed orange [`29 ?`] and
    left out of the analysis until the user accepts it, fixes a dot
    [then it counts too] or ignores it [no data point; reversible with
    *Use it again*]. The sidebar lists the open ones with seedling and
    hour, *Next suggestion* [N] jumps to the next. Decisions go into
    `suggestions` in cut_corrections.json.
  - Cut points: dark grey dots [line ends with no cut point found] merged
    into white: white is set automatically, cyan is the user's [white
    dots needed correcting about as often].
  - What the search cannot find, the user draws, starting from the
    neighbouring photo's line.
- **Seedlings never found** [e.g. the long faint one right of 41 in
  Sarah's series]: added by hand once, then followed by the same guided
  search. They get their own list, `m1`, `m2`, ..., so no automatic
  number changes [groups and corrections stay valid]. If the detection
  later finds the same plant, the hand-added one wins [to be decided
  then].
- **Lines running into background stripes:** in Sarah's series the bright
  vertical stripes of the plate join some midlines: seedling 22 is
  rejected in hour 0 [its line runs up the stem and down a stripe, so it
  counts as horizontal], and seedling 21's line runs up a stripe in hours
  0 and 1 [hour 1 is then not matched to 21]. First try a black card
  board behind the plate for a darker, even background; fix the
  detection afterwards if still needed.

- **Clean up the colours and marks** of the lines and cut points
  [overview, timelapse, app]: by now red / orange / brown / grey for the
  use, group colours in the app, dashed for not found, dashed orange
  for suggested lines, white / cyan dots and cyan rings for cut points. Fewer, clearer marks and one legend shared by all of them.

- **Find the settings for an experiment automatically:** photo quality
  differs a lot between series [light, contrast, background stripes,
  focus], and not every user has the time or knowledge to fine-tune the
  detection. One button that tries the detection settings on the
  experiment's own photos and keeps those that work best. To decide
  then: what "best" is measured by [e.g. seedlings found in most photos,
  few gaps and suggested lines, few fragments, lines as long as the
  stems; or the user's own corrections where there are some], which
  settings it may change, and whether it only proposes [before / after,
  as on the settings screen] or sets them.
  - Trying many settings on the same photos is fast only while the
    photos are kept [*Memory* in the sidebar, `hypophocus::plate::Memory`].
    That limit is not one of the settings to try: it changes the time a
    run takes, never the results. The button could set it for the
    computer, though: enough for all photos of the series, at most about
    a quarter of the computer's memory.
  - A switch for the kind of photo: light seedlings on a dark background
    [Sarah's] or dark seedlings on a light one [e.g. HypoQuantyl's
    photos, and maybe other labs']. Today the detection only looks for
    bright lines [`sato_bright`], so dark seedlings are not found at all;
    the switch could invert the photos before the detection. The
    automatic settings could also tell the two apart by themselves.
- **Copy the settings from another experiment** [idea; details when we
  tackle it]: for photos taken the same way, where the settings were
  already fine-tuned once. A button on the settings screen, next to
  *Restore default settings*, that offers the experiments in the list [or
  another settings.toml, e.g. from a colleague] and shows what would
  change before it does. Copies what is on the settings screen; the
  groups, selection, colours and corrections belong to the experiment and
  stay. To decide then: whether the scale and the hours between photos
  come along [same camera set-up: probably wanted], and whether a new
  experiment offers it right away.
- **Settings screen: show clearly why a setting can't be used**: where one
  depends on another that is off, only a faint, small line says so [*Not
  used: "Make timelapses" is off.*]. More of these show since timelapses
  are off by default. Ideas: a stronger colour or a symbol, a button right
  there that turns the other setting on [or jumps to it], and the
  dependent settings indented below the one they need.
- **Replicate plates in one experiment** [idea; details and questions
  when we tackle it]: add a second [maybe third] series of 24 photos to
  an existing experiment when the assay is repeated, to rule out effects
  of a single plate. Each plate is analysed and corrected as now; the
  final analysis compares the plates with each other and takes them
  together as one result per genotype [group].
- **Groupable experiments / experiment folders** [Sarah's idea; details
  and questions when we tackle it]: put experiments that belong together
  into a folder in the app's *Experiments* list. To decide then: whether
  folders only tidy the list or also exist on the disk, and how they
  relate to replicate plates [above], which are analysed together.
- **Scale from a ruler:** for future photos with a ruler in the picture,
  instead of the fixed `pix_per_mm`.
- **REGR map axis** [revisit later; Sarah first wants to learn more about
  it]: the distance axis of `regr_map.png` [and `regr_map_groups.png`]
  counts from the first measured point, 0.67 mm below the apex [as the
  title says], so its 0 is 0.67 mm from the apex; the curvature maps
  start at the apex. Maybe show the real distance from the apex [0.67,
  2, 4, ... mm]. Kept as it is for now.
- **Velocity fit at the apex:** the fit runs without HypoQuantyl's apex limit
  by default (`fit.apex_fraction`). Waiting for Sarah's decision.
- **Question for Sarah: brightness of infrared photos.** Colour photos are
  turned into grey with the standard formula for normal photos [30 % red,
  59 % green, 11 % blue: how bright the eye sees each colour]. In infrared
  photos these are no real colours [hence the blue tint], so a plain
  average of the three would be the more logical choice. How clearly the
  stems stand out in Sarah's series [median over the seedlings: stem
  brightness above the background, divided by the fine noise; higher is
  better]:

  | Brightness taken from | DSC_0056 | DSC_0068 | DSC_0079 |
  |---|---|---|---|
  | Standard formula [now] | 7.9 | 11.1 | 10.8 |
  | Plain average of the three | 8.3 | 11.4 | 10.8 |
  | Blue only | 7.9 | 10.4 | 9.8 |

  The average gains 5 % at most and would slightly change the measured
  numbers, so the formula is kept for now. If wanted, it should be a
  setting, so that users with normal colour photos aren't affected.
  **Sarah: do you want this setting?**

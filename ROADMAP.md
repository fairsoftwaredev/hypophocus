# Planned work

Ideas agreed on for later. Nothing here is built yet.

## GUI for checking and correcting a run

After a run, the user opens the result in a GUI, corrects it by hand, and
`hq plate` re-runs the analysis with those corrections. Everything the GUI
changes must also be saved to a file, so a corrected run can be repeated
without the GUI.

**Framework:** [GPUI](https://gpui.rs/), so the GUI is written in Rust like
the rest of `hq` and can call the analysis code directly.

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
  Today this is `select` and `exclude` in `plate.toml`.
- **Build groups** in the same sidebar: put seedlings into named groups,
  e.g. one per genotype. Today this is `[groups]` in `plate.toml`.
- **Sidebar, first draft: plain input fields.**
  - Per group, one field for the name and one for the seedling numbers,
    separated by commas, e.g. `1,4,5,23 ,26`. Spaces are ignored.
  - A number entered twice is counted once, and the user is told about the
    duplicate.
  - A seedling belongs to at most one group. If a number is entered in a
    second group, the user is warned and the seedling stays only in the
    first group.
  - The include and exclude fields work the same way: comma-separated
    numbers, spaces ignored, duplicates counted once with a notice.
  - The sidebar does not list the seedlings. The user reads the numbers
    off the image, where every seedling is labelled.
  - Selecting seedlings by clicking in the image is not part of the first
    draft.
- **Colour the seedlings by group,** so each group is easy to follow. The
  colours are the same as in the plots (`groups_overlay.png`), so a group
  looks the same in the GUI and in the graphs.

First step: write the detected cut points to a file that `hq plate` can read
back, so the GUI only has to edit files the command already understands
(cut points, `select`, `exclude`, `[groups]`).

## Other open items

- **Scale from a ruler:** for future photos with a ruler in the picture,
  instead of the fixed `pix_per_mm`.
- **Velocity fit at the apex:** the fit runs without HypoQuantyl's apex limit
  by default (`fit.apex_fraction`). Waiting for Sarah's decision.
- **Cotyledon cut:** a few tops stay uncut or are cut too deep. The GUI
  correction above is the planned fix.

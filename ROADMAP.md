# Planned work

Ideas agreed on for later. Nothing here is built yet.

## GUI for checking and correcting a run

After a run, the user opens the result in a GUI, corrects it by hand, and
`hq plate` re-runs the analysis with those corrections. Everything the GUI
changes must also be saved to a file, so a corrected run can be repeated
without the GUI.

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
- **Include and exclude seedlings.** Click seedlings in the overview to
  analyse them or leave them out. Today this is `select` and `exclude` in
  `plate.toml`.
- **Build groups.** Pick seedlings and put them into named groups, e.g. one
  per genotype. Today this is `[groups]` in `plate.toml`.
- **Maybe: colour the seedlings by group,** so each group is easy to follow.
  Use the same colours as `groups_overlay.png`, so a group looks the same in
  the GUI and in the plots.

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

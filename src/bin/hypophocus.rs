//! `hypophocus`: hypocotyl growth and bending on whole plates.

use anyhow::{bail, Context, Result};
use std::time::Instant;

const USAGE: &str = "\
hypophocus: hypocotyl growth and bending on whole plates photographed over time

Usage:
  hypophocus init [settings.toml]
      Write a settings file with every setting and its default
      [default: configuration/settings.toml, for running in the photo
      folder: it then finds the photos in .. and writes the results to
      ../results].
  hypophocus run <settings.toml> [--threads N]
      Find and number every seedling, follow it through the frames, and
      measure velocity and REGR along the hypocotyl, the fitted growth
      curves [per seedling and per group] and the bending. Writes the
      results folder [data.output]: raw_data/ [CSV tables, results.json],
      plots/ [overview.png with the numbered midlines, figures; fits/]
      and timelapse/.
      --threads N   use N threads [default: all cores]
      Cut points corrected by hand are read from cut_corrections.json
      next to the settings file; the cut points used go to cuts.json
      and the midlines to midlines.json there.
  hypophocus clear-cuts <settings.toml> [--image NAME] [--seedling N] [--cut top|bottom]
      Delete cut corrections from cut_corrections.json: all of them, or
      only those matching every option given, e.g. --image DSC_0079 for
      one photo, or --image DSC_0079 --seedling 14 --cut top for one point.
  hypophocus --version
";

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run_plate(&args[1..]),
        Some("init") => init(&args[1..]),
        Some("clear-cuts") => clear_cuts(&args[1..]),
        Some("--version") | Some("-V") => {
            println!("hypophocus {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("help") | Some("--help") | Some("-h") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => bail!("unknown command '{other}'\n\n{USAGE}"),
    }
}

fn init(args: &[String]) -> Result<()> {
    let path = args
        .first()
        .map_or("configuration/settings.toml", String::as_str);
    if std::path::Path::new(path).exists() {
        bail!("{path} exists already; not overwritten");
    }
    if let Some(d) = std::path::Path::new(path).parent() {
        if !d.as_os_str().is_empty() {
            std::fs::create_dir_all(d)
                .with_context(|| format!("could not make {}", d.display()))?;
        }
    }
    std::fs::write(path, hypophocus::plate::TEMPLATE)
        .with_context(|| format!("could not write {path}"))?;
    println!(
        "Wrote {path}: check [data] images and [detection] pix_per_mm, then run hypophocus run {path}"
    );
    Ok(())
}

fn clear_cuts(args: &[String]) -> Result<()> {
    use hypophocus::plate::{cuts, PlateConfig};
    let (mut file, mut image, mut seedling, mut cut) = (None, None, None, None);
    let mut i = 0;
    while i < args.len() {
        let value = || {
            args.get(i + 1)
                .with_context(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--image" => image = Some(value()?.clone()),
            "--seedling" => {
                seedling = Some(
                    value()?
                        .parse::<usize>()
                        .context("--seedling needs a number")?,
                )
            }
            "--cut" => cut = Some(value()?.parse::<cuts::End>()?),
            a if file.is_none() && !a.starts_with("--") => {
                file = Some(a.to_string());
                i += 1;
                continue;
            }
            a => bail!("unexpected argument '{a}'\n\n{USAGE}"),
        }
        i += 2;
    }
    let Some(file) = file else {
        bail!("clear-cuts needs the settings file\n\n{USAGE}")
    };
    let cfg = PlateConfig::load(std::path::Path::new(&file))?;
    let path = cfg.config_dir().join(cuts::CORRECTIONS);
    let Some(mut c) = cuts::Corrections::load(&path)? else {
        println!("No corrections: {} does not exist", path.display());
        return Ok(());
    };
    // The photo may be given with its extension; any other dot is part of
    // its name
    let image = image.map(|i| {
        let p = std::path::Path::new(&i);
        let ext = cfg.data.extension.trim_start_matches('.');
        let given = (p.extension()).is_some_and(|x| x.eq_ignore_ascii_case(ext));
        let name = if given { p.file_stem() } else { p.file_name() };
        name.unwrap_or_default().to_string_lossy().into_owned()
    });
    let n = c.remove(image.as_deref(), seedling, cut);
    c.save(&path)?;
    println!(
        "Deleted {n} cut correction(s), {} left in {}",
        c.corrections.len(),
        path.display()
    );
    Ok(())
}

fn run_plate(args: &[String]) -> Result<()> {
    use hypophocus::plate::{output::write_all, run, PlateConfig};
    match args.first().map(String::as_str) {
        Some("init") => return init(&args[1..]),
        Some("clear-cuts") => return clear_cuts(&args[1..]),
        _ => {}
    }
    let mut file = None;
    let mut threads = 0usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--threads" => {
                threads = args
                    .get(i + 1)
                    .and_then(|v| v.parse().ok())
                    .context("--threads needs a number")?;
                i += 1;
            }
            a if file.is_none() => file = Some(a.to_string()),
            a => bail!("unexpected argument '{a}'\n\n{USAGE}"),
        }
        i += 1;
    }
    let Some(file) = file else {
        bail!("run needs a settings file [hypophocus init writes one]\n\n{USAGE}")
    };
    if threads > 0 {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build_global()
            .ok();
    }
    let t = Instant::now();
    let cfg = PlateConfig::load(std::path::Path::new(&file))?;
    let d = &cfg.detection;
    println!(
        "hypophocus: {:.2} pixels / mm, {} h per frame; ridge {} / {} percentile, contrast >= {} x median, apex extension {}, root cut {}, cotyledon cut {}, corrections carried over {}",
        d.pix_per_mm,
        cfg.data.hours_per_frame,
        d.ridge_percentile,
        d.ridge_low_percentile,
        d.min_contrast,
        if d.extend_apex { format!("on [{}]", d.extend_threshold) } else { "off".into() },
        if d.cut_root { "on" } else { "off" },
        if d.cut_cotyledons { "on" } else { "off" },
        if d.carry_corrections { "on" } else { "off" }
    );
    println!(
        "Growth: {} | Bending: tip angle {} | curvature {} | select {:?} exclude {:?}",
        if cfg.growth.regr { "on" } else { "off" },
        if cfg.bending.tip_angle { "on" } else { "off" },
        if cfg.bending.curvature { "on" } else { "off" },
        cfg.data.select,
        cfg.data.exclude
    );
    let r = run(&cfg, &|s| println!("{s}"))?;
    let dir = write_all(&cfg, &r)?;
    let dir = dir.canonicalize().unwrap_or(dir);
    println!(
        "Done in {}: results in {}",
        hypophocus::plate::duration(t.elapsed()),
        dir.display()
    );
    Ok(())
}

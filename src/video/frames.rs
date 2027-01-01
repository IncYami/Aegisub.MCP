use crate::subtitle::{Document, Result, error};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::{io::Cursor, path::Path};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Original,
    Subtitles,
    Composite,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrameArgs {
    pub mode: Mode,
    video_path: Option<String>,
    ass_path: Option<String>,
    /// Use fonts from this local directory when rendering ASS.
    #[serde(default)]
    fonts_dir: Option<String>,
    expected_revision: Option<String>,
    /// Sample up to six times on the subtitle timeline, in milliseconds.
    #[serde(default)]
    timestamps_ms: Vec<u64>,
    /// Instead of timestamps, sample each selected event at its midpoint.
    #[serde(default)]
    event_ids: Vec<usize>,
    /// Video time equals subtitle time plus this offset.
    #[serde(default)]
    offset_ms: i64,
    /// Use full canvas pixels before scaling.
    crop: Option<Crop>,
    /// Limit the output width. The default is 960 pixels.
    max_width: Option<u32>,
    /// Return PNG image blocks only on request.
    #[serde(default)]
    include_images: bool,
}

#[derive(Serialize)]
pub struct FrameReport {
    revision: Option<String>,
    renderer: &'static str,
    canvas: [u32; 2],
    play_res: Option<(u32, u32)>,
    crop: Option<Crop>,
    frames: Vec<Sample>,
    #[serde(skip)]
    pub images: Vec<Vec<u8>>,
}

#[derive(Serialize)]
struct Sample {
    time_ms: u64,
    video_time_ms: Option<u64>,
    active_ids: Vec<usize>,
    width: u32,
    height: u32,
    image_index: Option<usize>,
}

pub(crate) fn ms(time: &str) -> Result<u64> {
    crate::subtitle::ass::events::validate_time(time, "event time")
}

pub(crate) fn play_res(content: &str) -> Result<(u32, u32)> {
    let data = crate::subtitle::ass::properties::parse(content);
    let axis = |name: &str| {
        let mut values = data
            .lines
            .iter()
            .filter(|l| {
                !l.comment
                    && l.section
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case("Script Info"))
                    && l.key
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(name))
            })
            .filter_map(|l| l.value_range.clone());
        let value = values
            .next()
            .and_then(|r| content.get(r))
            .and_then(|s| s.parse::<u32>().ok());
        match value {
            Some(v @ 1..=8192) if values.next().is_none() => Ok(v),
            _ => Err(error(format!("Supply one valid {name} from 1 to 8192"))),
        }
    };
    let size = (axis("PlayResX")?, axis("PlayResY")?);
    if size.0 * size.1 > 16_777_216 {
        return Err(error("Script canvas exceeds 16 megapixels"));
    }
    Ok(size)
}

fn times(args: &FrameArgs, intervals: &[(u64, u64)]) -> Result<Vec<u64>> {
    if args.timestamps_ms.is_empty() == args.event_ids.is_empty()
        || args.timestamps_ms.len().max(args.event_ids.len()) > 6
    {
        return Err(error("Supply one to six timestamps_ms or event_ids"));
    }
    if !args.timestamps_ms.is_empty() {
        return Ok(args.timestamps_ms.clone());
    }
    args.event_ids
        .iter()
        .map(|id| {
            let &(start, end) = id
                .checked_sub(1)
                .and_then(|i| intervals.get(i))
                .ok_or_else(|| error(format!("Unknown event {id}")))?;
            if start >= end {
                return Err(error("Cannot sample an empty interval"));
            }
            Ok(start + (end - start) / 2)
        })
        .collect()
}

pub fn render_frames(args: FrameArgs) -> Result<FrameReport> {
    let overlay = !matches!(args.mode, Mode::Original);
    let video = match args.mode {
        Mode::Subtitles => None,
        _ => Some(
            args.video_path
                .as_deref()
                .ok_or_else(|| error("Supply video_path"))?,
        ),
    };
    if video.is_none() && args.offset_ms != 0 {
        return Err(error("An offset requires video"));
    }
    let doc = if let Some(path) = &args.ass_path {
        if !Path::new(path)
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("ass"))
        {
            return Err(error("Expected an .ass file"));
        }
        let d = Document::open(Path::new(path))?;
        if args.expected_revision.as_ref() != Some(&d.revision) {
            return Err(error("Supply the current expected_revision"));
        }
        Some(d)
    } else {
        if overlay || args.expected_revision.is_some() {
            return Err(error("Supply ass_path"));
        }
        None
    };
    let intervals = doc
        .iter()
        .flat_map(|d| &d.events)
        .map(|e| Ok((ms(&e.start)?, ms(&e.end)?)))
        .collect::<Result<Vec<_>>>()?;
    let times = times(&args, &intervals)?;
    if args.fonts_dir.is_some() && !overlay {
        return Err(error("fonts_dir requires ASS rendering"));
    }
    let local_fonts = super::render::LocalFonts::new(args.fonts_dir.as_deref())?;
    let res = doc.as_ref().map(|d| play_res(&d.content)).transpose()?;
    let (w, h) = match video {
        Some(path) => super::render::dimensions(path)?,
        None => res.ok_or_else(|| error("Missing script resolution"))?,
    };
    let limit = args.max_width.unwrap_or(960);
    if !(1..=4096).contains(&limit)
        || args.crop.as_ref().is_some_and(|r| {
            r.width == 0
                || r.height == 0
                || r.width > w
                || r.height > h
                || r.x > w - r.width
                || r.y > h - r.height
        })
    {
        return Err(error("Invalid crop or max_width (1 to 4096)"));
    }
    let mut report = FrameReport {
        revision: doc.as_ref().map(|d| d.revision.clone()),
        renderer: if overlay { "FFmpeg/libass" } else { "FFmpeg" },
        canvas: [w, h],
        play_res: res,
        crop: args.crop,
        frames: vec![],
        images: vec![],
    };
    let mut bytes = 0;
    for time in times {
        if time > 2_147_483_647 {
            return Err(error("Timestamp out of range"));
        }
        let video_time_ms = video
            .map(|_| {
                time.checked_add_signed(args.offset_ms)
                    .filter(|v| *v <= 2_147_483_647)
                    .ok_or_else(|| error("Video timestamp out of range"))
            })
            .transpose()?;
        let active_ids = intervals
            .iter()
            .enumerate()
            .filter_map(|(i, &(s, e))| (s <= time && time < e).then_some(i + 1))
            .collect();
        let mut pixels = local_fonts.render(
            video,
            if overlay {
                doc.as_ref().map(|d| d.content.as_str())
            } else {
                None
            },
            time,
            args.offset_ms,
            w,
            h,
        )?;
        if pixels.dimensions() != (w, h) {
            return Err(error("Unexpected frame dimensions"));
        }
        if let Some(c) = &report.crop {
            pixels = image::imageops::crop_imm(&pixels, c.x, c.y, c.width, c.height).to_image();
        }
        if pixels.width() > limit {
            let height = (u64::from(pixels.height()) * u64::from(limit) / u64::from(pixels.width()))
                .max(1) as u32;
            pixels = image::imageops::resize(
                &pixels,
                limit,
                height,
                image::imageops::FilterType::Triangle,
            );
        }
        let mut sample = Sample {
            time_ms: time,
            video_time_ms,
            active_ids,
            width: pixels.width(),
            height: pixels.height(),
            image_index: None,
        };
        if args.include_images {
            let mut png = Cursor::new(Vec::new());
            pixels
                .write_to(&mut png, image::ImageFormat::Png)
                .map_err(|e| error(e.to_string()))?;
            bytes += png.get_ref().len();
            if bytes > 6 * 1024 * 1024 {
                return Err(error(
                    "PNG batch exceeds 6 MiB. Reduce the crop, width or count.",
                ));
            }
            sample.image_index = Some(report.images.len());
            report.images.push(png.into_inner());
        }
        report.frames.push(sample);
    }
    if let (Some(path), Some(revision)) = (&args.ass_path, &report.revision)
        && Document::open(Path::new(path))?.revision != *revision
    {
        return Err(error("Subtitle changed during rendering"));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_ass_clock_and_checks_geometry() {
        assert_eq!(ms("0:00:01.23").unwrap(), 1230);
        assert_eq!(
            play_res("[Script Info]\nPlayResX: 640\nPlayResY: 360\n").unwrap(),
            (640, 360)
        );
        assert!(play_res("[Script Info]\nPlayResX: 0\nPlayResY: 360\n").is_err());
    }
    #[test]
    fn validates_selection_and_samples_midpoint() {
        let mut a: FrameArgs =
            serde_json::from_str(r#"{"mode":"subtitles","event_ids":[1]}"#).unwrap();
        assert_eq!(times(&a, &[(120, 321)]).unwrap(), vec![220]);
        assert!(times(&a, &[]).is_err());
        a.timestamps_ms.push(99);
        assert!(times(&a, &[(120, 321)]).is_err());
        a.event_ids.clear();
        a.timestamps_ms = vec![5; 7];
        assert!(times(&a, &[]).is_err());
    }

    #[test]
    fn accepts_optional_local_fonts_directory() {
        let args: FrameArgs = serde_json::from_str(
            r#"{"mode":"subtitles","timestamps_ms":[0],"fonts_dir":"C:\\fonts' & more"}"#,
        )
        .unwrap();
        assert_eq!(args.fonts_dir.as_deref(), Some("C:\\fonts' & more"));
        let args: FrameArgs =
            serde_json::from_str(r#"{"mode":"subtitles","timestamps_ms":[0]}"#).unwrap();
        assert!(args.fonts_dir.is_none());
    }
}

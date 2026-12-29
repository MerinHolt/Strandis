//! CLI argument parsing for `capture-bench`.

use strandis_win32::{CaptureBackendPreference, EncodeQuality};

pub(crate) const USAGE: &str = "\
usage: capture-bench [--frames N] [--warmup N] [--quality Q] [--cursor-test-frames N]
                     [--backend auto|dxgi|gdi]
  --frames N              measured frames per quality (default 120)
  --warmup N              discarded warmup frames per quality (default 10)
  --quality Q             run only one quality in 40..=85 (default runs 55 and 75)
  --cursor-test-frames N  short composite=false/true comparison (default 30, 0 disables)
  --backend MODE          capture backend: auto (default), dxgi or gdi";

pub(crate) struct Args {
    pub(crate) frames: usize,
    pub(crate) warmup: usize,
    pub(crate) qualities: Vec<u8>,
    pub(crate) cursor_test_frames: usize,
    pub(crate) backend: CaptureBackendPreference,
}

pub(crate) fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut args = Args {
        frames: 120,
        warmup: 10,
        qualities: vec![EncodeQuality::DEFAULT, EncodeQuality::HIGH],
        cursor_test_frames: 30,
        backend: CaptureBackendPreference::default(),
    };
    let mut quality_override: Option<u8> = None;
    let mut index = 0;
    while index < raw.len() {
        let flag = raw[index].as_str();
        let value = raw
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--frames" => args.frames = parse_usize(flag, value)?,
            "--warmup" => args.warmup = parse_usize(flag, value)?,
            "--cursor-test-frames" => args.cursor_test_frames = parse_usize(flag, value)?,
            "--quality" => {
                let parsed: u8 = value
                    .parse()
                    .map_err(|_| format!("invalid value for --quality: {value}"))?;
                EncodeQuality::new(parsed).map_err(|error| error.to_string())?;
                quality_override = Some(parsed);
            }
            "--backend" => {
                args.backend = value
                    .parse()
                    .map_err(|_: String| format!("invalid value for --backend: {value}"))?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        index += 2;
    }
    if args.frames == 0 {
        return Err("--frames must be at least 1".to_string());
    }
    if args.qualities.is_empty() {
        return Err("--quality produced no qualities".to_string());
    }
    if let Some(quality) = quality_override {
        args.qualities = vec![quality];
    }
    Ok(args)
}

fn parse_usize(flag: &str, value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("invalid value for {flag}: {value}"))
}

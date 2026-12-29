//! Sample summarization for the capture benchmark.

pub struct Latency {
    pub mean: f64,
    pub p50: f64,
    pub p95: f64,
    pub max: f64,
}

pub struct SizeSummary {
    pub mean: f64,
    pub min: usize,
    pub max: usize,
}

/// Mean, nearest-rank p50/p95 and max of millisecond samples.
pub fn summarize(samples: &[f64]) -> Latency {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let count = sorted.len();
    if count == 0 {
        return Latency {
            mean: 0.0,
            p50: 0.0,
            p95: 0.0,
            max: 0.0,
        };
    }
    let percentile = |percent: f64| -> f64 {
        let rank = ((percent / 100.0) * count as f64).ceil() as usize;
        let index = rank.saturating_sub(1).min(count - 1);
        sorted[index]
    };
    let sum: f64 = sorted.iter().sum();
    Latency {
        mean: sum / count as f64,
        p50: percentile(50.0),
        p95: percentile(95.0),
        max: sorted[count - 1],
    }
}

/// Mean, min and max of byte-size samples.
pub fn summarize_sizes(samples: &[usize]) -> SizeSummary {
    let count = samples.len();
    if count == 0 {
        return SizeSummary {
            mean: 0.0,
            min: 0,
            max: 0,
        };
    }
    let sum: usize = samples.iter().sum();
    let min = samples.iter().copied().min().unwrap_or(0);
    let max = samples.iter().copied().max().unwrap_or(0);
    SizeSummary {
        mean: sum as f64 / count as f64,
        min,
        max,
    }
}

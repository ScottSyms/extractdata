use std::path::PathBuf;

/// Build the S3 prefix for listing a specific day's partition.
pub fn day_prefix(base_prefix: &str, source: &str, year: i32, month: u32, day: u32) -> String {
    format!(
        "{}/source={}/year={:04}/month={:02}/day={:02}/",
        base_prefix.trim_end_matches('/'),
        source,
        year,
        month,
        day,
    )
}

/// Build the local output path for a hive-partitioned file.
pub fn hive_output_path(
    output_dir: &str,
    source: &str,
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    filename: &str,
) -> PathBuf {
    let path = format!(
        "{}/source={}/year={:04}/month={:02}/day={:02}/hour={:02}/minute={:02}/{}",
        output_dir.trim_end_matches('/'),
        source,
        year,
        month,
        day,
        hour,
        minute,
        filename,
    );
    PathBuf::from(path)
}

/// Parse partition info from a file key like:
/// `prefix/source=NAME/year=YYYY/month=MM/day=DD/minute=mm/file.parquet`
/// Returns (source, year, month, day, hour, minute, filename).
pub fn parse_file_key(key: &str) -> Option<(String, i32, u32, u32, u32, u32, String)> {
    let key = key.trim_end_matches('/');
    let parts: Vec<&str> = key.split('/').collect();

    let filename = parts.last()?.to_string();

    let mut source: Option<String> = None;
    let mut year: Option<i32> = None;
    let mut month: Option<u32> = None;
    let mut day: Option<u32> = None;
    let mut hour: Option<u32> = None;
    let mut minute: Option<u32> = None;

    for part in &parts {
        if let Some(s) = part.strip_prefix("source=") {
            source = Some(s.to_string());
        } else if let Some(y) = part.strip_prefix("year=") {
            year = Some(y.parse().ok()?);
        } else if let Some(m) = part.strip_prefix("month=") {
            month = Some(m.parse().ok()?);
        } else if let Some(d) = part.strip_prefix("day=") {
            day = Some(d.parse().ok()?);
        } else if let Some(h) = part.strip_prefix("hour=") {
            hour = Some(h.parse().ok()?);
        } else if let Some(m) = part.strip_prefix("minute=") {
            minute = Some(m.parse().ok()?);
        }
    }

    Some((source?, year?, month?, day?, hour.unwrap_or(0), minute?, filename))
}

/// Check if a parsed minute falls within the requested range.
pub fn minute_in_range(
    minute: u32,
    is_start_day: bool,
    is_end_day: bool,
    start_minute: u32,
    end_minute: u32,
) -> bool {
    match (is_start_day, is_end_day) {
        (true, true) => minute >= start_minute && minute <= end_minute,
        (true, false) => minute >= start_minute,
        (false, true) => minute <= end_minute,
        (false, false) => true,
    }
}

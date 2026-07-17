use crate::app::{Phase, SharedState};
use crate::partition;
use anyhow::Result;
use chrono::NaiveDate;
use chrono::Datelike;
use futures::StreamExt;
use object_store::{ObjectMeta, ObjectStore};
use parquet::arrow::async_reader::ParquetObjectReader;
use parquet::arrow::{ArrowWriter, ParquetRecordBatchStreamBuilder};
use parquet::file::properties::WriterProperties;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;


pub async fn list_files_for_range(
    lister: &crate::lister::S3Lister,
    base_prefix: &str,
    source: &str,
    start_date: NaiveDate,
    end_date: NaiveDate,
    state: &SharedState,
) -> Result<Vec<ObjectMeta>> {
    let mut all = Vec::new();
    let total_days = (end_date - start_date).num_days() as u32 + 1;
    let mut day_num = 0u32;
    let mut d = start_date;
    while d <= end_date {
        day_num += 1;
        let prefix = partition::day_prefix(base_prefix, source, d.year(), d.month(), d.day());
        {
            let mut s = state.write().await;
            s.progress.push_log(format!(
                "Listing day {}/{}: {:04}-{:02}-{:02}",
                day_num, total_days, d.year(), d.month(), d.day()
            ));
        }
        match lister.list_prefix(&prefix).await {
            Ok(files) => all.extend(files),
            Err(e) => {
                let mut s = state.write().await;
                s.progress
                    .push_log(format!("  Warning: no files for {:04}-{:02}-{:02} ({})", d.year(), d.month(), d.day(), e));
            }
        }
        d += chrono::Duration::days(1);
    }
    Ok(all)
}

pub async fn extract_hive_partitioned(
    store: Arc<dyn ObjectStore>,
    files: Vec<ObjectMeta>,
    output_dir: &str,
    source: &str,
    state: SharedState,
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let total = files.len();
    for (i, meta) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }

        let key = meta.location.as_ref();
        let parsed = partition::parse_file_key(key)
            .ok_or_else(|| anyhow::anyhow!("Cannot parse path: {key}"))?;
        let (_, year, month, day, hour, minute, filename) = parsed;

        let out_path =
            partition::hive_output_path(output_dir, source, year, month, day, hour, minute, &filename);

        let file_size = meta.size as u64;

        {
            let mut s = state.write().await;
            s.progress.push_log(format!(
                "[{}/{}] Downloading {} ({})",
                i + 1,
                total,
                filename,
                crate::progress::fmt_bytes(file_size),
            ));
        }

        if let Some(parent) = out_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let data = store.get(&meta.location).await?.bytes().await?;
        tokio::fs::write(&out_path, data).await?;

        {
            let mut s = state.write().await;
            s.progress.files_processed += 1;
            s.progress.bytes_processed += file_size;
            s.progress.current_file = filename;
        }
    }
    Ok(())
}

pub async fn extract_monolithic(
    store: Arc<dyn ObjectStore>,
    files: Vec<ObjectMeta>,
    output_path: PathBuf,
    state: SharedState,
    cancel: Arc<AtomicBool>,
    start_minute: u32,
    end_minute: u32,
) -> Result<()> {
    if files.is_empty() {
        anyhow::bail!("No files to extract");
    }

    if let Some(parent) = output_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    // Determine date bounds for minute filtering
    let first_key = files[0].location.as_ref();
    let last_key = files[files.len() - 1].location.as_ref();
    let first_parsed = partition::parse_file_key(first_key)
        .ok_or_else(|| anyhow::anyhow!("Cannot parse path: {first_key}"))?;
    let last_parsed = partition::parse_file_key(last_key)
        .ok_or_else(|| anyhow::anyhow!("Cannot parse path: {last_key}"))?;
    let start_date =
        NaiveDate::from_ymd_opt(first_parsed.1, first_parsed.2, first_parsed.3).unwrap();
    let end_date =
        NaiveDate::from_ymd_opt(last_parsed.1, last_parsed.2, last_parsed.3).unwrap();

    let file = std::fs::File::create(&output_path)?;
    let props = WriterProperties::builder().build();
    let mut writer: Option<ArrowWriter<std::fs::File>> = None;
    let total = files.len();

    for (i, meta) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            if let Some(w) = writer.take() {
                let _ = w.close();
            }
            let _ = tokio::fs::remove_file(&output_path).await;
            return Ok(());
        }

        let key = meta.location.as_ref();
        let parsed = match partition::parse_file_key(key) {
            Some(p) => p,
            None => continue,
        };
        let (_, year, month, day, _hour, minute, filename) = &parsed;

        // Filter by minute within the range
        let file_date = NaiveDate::from_ymd_opt(*year, *month, *day).unwrap();
        let is_start = file_date == start_date;
        let is_end = file_date == end_date;
        if !partition::minute_in_range(*minute, is_start, is_end, start_minute, end_minute) {
            {
                let mut s = state.write().await;
                s.progress.files_processed += 1;
            }
            continue;
        }

        {
            let mut s = state.write().await;
            s.progress.push_log(format!(
                "[{}/{}] Merging {} ({})",
                i + 1,
                total,
                filename,
                crate::progress::fmt_bytes(meta.size as u64),
            ));
        }

        let reader = ParquetObjectReader::new(Arc::clone(&store), meta.clone());
        let builder = ParquetRecordBatchStreamBuilder::new(reader).await?;

        if writer.is_none() {
            let s = builder.schema().clone();
            writer = Some(ArrowWriter::try_new(
                file.try_clone()?,
                s,
                Some(props.clone()),
            )?);
        }

        let mut stream = builder.build()?;

        while let Some(batch_result) = stream.next().await {
            let batch = batch_result?;
            if let Some(ref mut w) = writer {
                w.write(&batch)?;
            }
        }

        {
            let mut s = state.write().await;
            s.progress.files_processed += 1;
            s.progress.bytes_processed += meta.size as u64;
            s.progress.current_file = filename.clone();
        }
    }

    if let Some(w) = writer.take() {
        w.close()?;
    }

    Ok(())
}

pub async fn run_extraction(
    store: Arc<dyn ObjectStore>,
    lister: crate::lister::S3Lister,
    base_prefix: String,
    source: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    start_minute: u32,
    end_minute: u32,
    output_dir: String,
    output_mode: super::app::OutputMode,
    mono_filename: String,
    state: SharedState,
    cancel: Arc<AtomicBool>,
) {
    {
        let mut s = state.write().await;
        s.progress.push_log(format!(
            "Starting listing: {} to {} (source={})",
            start_date, end_date, source
        ));
    }

    let listing_result = list_files_for_range(
        &lister,
        &base_prefix,
        &source,
        start_date,
        end_date,
        &state,
    )
    .await;

    let files = match listing_result {
        Ok(f) => {
            let total_bytes: u64 = f.iter().map(|m| m.size as u64).sum();
            {
                let mut s = state.write().await;
                s.progress.total_files = f.len() as u64;
                s.progress.bytes_total = total_bytes;
                s.progress.phase = Phase::Extracting;
                s.progress.push_log(format!(
                    "Found {} files (total {})",
                    f.len(),
                    crate::progress::fmt_bytes(total_bytes),
                ));
            }
            f
        }
        Err(e) => {
            let mut s = state.write().await;
            s.progress.phase = Phase::Error(e.to_string());
            s.progress.push_log(format!("Listing failed: {e}"));
            return;
        }
    };

    if files.is_empty() {
        let mut s = state.write().await;
        s.progress.phase = Phase::Error("No files found in the specified range.".to_string());
        s.progress.push_log("No files found — check your date range and source.");
        return;
    }

    let result = match output_mode {
        super::app::OutputMode::HivePartitioned => {
            extract_hive_partitioned(
                store,
                files,
                &output_dir,
                &source,
                Arc::clone(&state),
                Arc::clone(&cancel),
            )
            .await
        }
        super::app::OutputMode::Monolithic => {
            let out_path = PathBuf::from(&output_dir).join(&mono_filename);
            extract_monolithic(
                store,
                files,
                out_path,
                Arc::clone(&state),
                Arc::clone(&cancel),
                start_minute,
                end_minute,
            )
            .await
        }
    };

    let mut s = state.write().await;
    match result {
        Ok(()) => {
            if cancel.load(Ordering::Relaxed) {
                s.progress.phase = Phase::Cancelled;
                s.progress.push_log("Extraction cancelled.");
            } else {
                s.progress.phase = Phase::Done;
                s.progress.push_log("Extraction complete.");
            }
        }
        Err(e) => {
            s.progress.phase = Phase::Error(e.to_string());
            s.progress.push_log(format!("Extraction failed: {e}"));
        }
    }
}

# extractdata

TUI tool for extracting Hive-partitioned Parquet data from S3 by date range. Built with Rust, ratatui, and the Apache Arrow/Parquet ecosystem.

## S3 Path Pattern

The tool expects data organized under Hive-style partitions:

```
{bucket}/{prefix}/source={name}/year={YYYY}/month={MM}/day={DD}/minute={mm}/{filename}.parquet
```

## Usage

```
extractdata [-c <config>]
```

| Arg | Default | Description |
|---|---|---|
| `-c`, `--config` | `./config.toml` | Path to S3 config file |

### Navigation

| Key | Screen | Action |
|---|---|---|
| Tab / Enter | Form | Next field |
| Shift+Tab | Form | Previous field |
| Left / Right | Form (Mode field) | Toggle Hive/Monolithic |
| Enter | Form (button) | Trigger action |
| Esc | Any | Quit |
| C | Progress | Cancel extraction |
| B | Progress (done) | Back to form |
| Q | Any | Quit |

## Configuration

`config.toml` — S3-compatible object store credentials:

```toml
endpoint = "s3.example.com:9000"
key_id = "YOUR_ACCESS_KEY"
secret = "YOUR_SECRET_KEY"
url_style = "path"
use_ssl = false
```

## Form Fields

### S3 Configuration
- **Bucket** — S3 bucket name
- **Prefix** — Base key prefix (everything before `source=`)
- **Region** — AWS region (default: `us-east-1`)
- **Source** — Data source name matching the `source=` partition. Press Enter or `[Discover]` to auto-discover available sources from S3

### Date Range
Separate number fields for start and end: Year (4-digit), Month (1-12), Day (1-31), Hour (0-23), Minute (0-59)

### Output Configuration
- **Directory** — Local output path
- **Mode** — `Hive-partitioned` (preserves partition structure) or `Monolithic` (single file)
- **Filename** — Output filename (monolithic mode only, default: `{source}.parquet`)

## Output Modes

### Hive-partitioned
Downloads each file byte-for-byte to a mirrored directory tree:

```
{output_dir}/source={name}/year={YYYY}/month={MM}/day={DD}/minute={mm}/{filename}.parquet
```

Original filenames, partition structure, and parquet schemas are preserved exactly.

### Monolithic
Streams all matching files through the Arrow/Parquet reader and concatenates row groups into a single `.parquet` file. Source column names, types, and case are preserved.

## Extraction

After clicking `[Start Extract]`, the progress screen shows:
- Current phase (Listing / Extracting / Done / Error)
- Files found and processed (progress bar + counts)
- Data volume processed (bytes progress bar)
- Current file being processed
- Cancel option (`C` key)

On completion, press `B` to return to the form or `Q` to quit.

## Dependencies

- `clap` — CLI argument parsing
- `tokio` — Async runtime
- `object_store` — S3 object storage access
- `parquet` / `arrow` — Parquet read/write
- `ratatui` + `crossterm` — TUI framework
- `reqwest` + `quick-xml` + `sha2` + `hmac` — Raw SigV4-signed S3 ListObjectsV2
- `chrono` — Date handling
- `serde` / `toml` — Config deserialization

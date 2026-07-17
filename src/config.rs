use anyhow::Result;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub endpoint: String,
    pub key_id: String,
    pub secret: String,
    pub url_style: String,
    pub use_ssl: bool,

    // Optional form defaults
    pub bucket: Option<String>,
    pub prefix: Option<String>,
    pub region: Option<String>,
    pub source: Option<String>,
    pub start_year: Option<i32>,
    pub start_month: Option<u32>,
    pub start_day: Option<u32>,
    pub start_hour: Option<u32>,
    pub start_minute: Option<u32>,
    pub end_year: Option<i32>,
    pub end_month: Option<u32>,
    pub end_day: Option<u32>,
    pub end_hour: Option<u32>,
    pub end_minute: Option<u32>,
    pub output_dir: Option<String>,
    pub output_mode: Option<String>,
    pub mono_filename: Option<String>,
}

impl Config {
    pub fn from_file(path: &PathBuf) -> Result<Self> {
        let contents = std::fs::read_to_string(path)?;
        let config: Config = toml::from_str(&contents)?;
        Ok(config)
    }
}

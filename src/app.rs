use crate::config::Config;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Screen {
    Form,
    Progress,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Idle,
    Listing,
    Extracting,
    Done,
    Cancelled,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutputMode {
    HivePartitioned,
    Monolithic,
}

#[derive(Debug, Clone)]
pub struct ProgressState {
    pub phase: Phase,
    pub total_files: u64,
    pub files_processed: u64,
    pub bytes_total: u64,
    pub bytes_processed: u64,
    pub current_file: String,
    pub log: Vec<String>,
    pub log_scroll: usize,
}

impl ProgressState {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            total_files: 0,
            files_processed: 0,
            bytes_total: 0,
            bytes_processed: 0,
            current_file: String::new(),
            log: Vec::new(),
            log_scroll: 0,
        }
    }

    pub fn push_log(&mut self, msg: impl Into<String>) {
        let ts = chrono::Local::now().format("%H:%M:%S");
        self.log.push(format!("[{}] {}", ts, msg.into()));
        if self.log.len() > 100 {
            self.log.remove(0);
        }
    }
}

pub struct AppState {
    pub screen: Screen,
    pub focus: usize,
    pub message: String,
    pub config_path: PathBuf,

    pub bucket: String,
    pub prefix: String,
    pub region: String,
    pub source: String,
    pub sources: Vec<String>,

    pub start_year: String,
    pub start_month: String,
    pub start_day: String,
    pub start_hour: String,
    pub start_minute: String,
    pub end_year: String,
    pub end_month: String,
    pub end_day: String,
    pub end_hour: String,
    pub end_minute: String,

    pub output_dir: String,
    pub output_mode: OutputMode,
    pub mono_filename: String,

    pub progress: ProgressState,
    pub cancel: Arc<AtomicBool>,
    pub extract_handle: Option<tokio::task::JoinHandle<()>>,
}

impl AppState {
    pub fn new(config_path: PathBuf, cfg: Option<&Config>) -> Self {
        let opt_str = |s: &Option<String>| s.clone().unwrap_or_default();

        let region = cfg
            .and_then(|c| c.region.as_ref())
            .map(|s| s.as_str())
            .unwrap_or("us-east-1")
            .to_string();

        let mode = match cfg.and_then(|c| c.output_mode.as_ref()).map(|s| s.as_str()) {
            Some("monolithic") => OutputMode::Monolithic,
            _ => OutputMode::HivePartitioned,
        };

        Self {
            screen: Screen::Form,
            focus: 0,
            message: String::new(),
            config_path,

            bucket: cfg.map(|c| opt_str(&c.bucket)).unwrap_or_default(),
            prefix: cfg.map(|c| opt_str(&c.prefix)).unwrap_or_default(),
            region,
            source: cfg.map(|c| opt_str(&c.source)).unwrap_or_default(),
            sources: Vec::new(),

            start_year: cfg.and_then(|c| c.start_year).map(|v| v.to_string()).unwrap_or_default(),
            start_month: cfg.and_then(|c| c.start_month).map(|v| v.to_string()).unwrap_or_default(),
            start_day: cfg.and_then(|c| c.start_day).map(|v| v.to_string()).unwrap_or_default(),
            start_hour: cfg.and_then(|c| c.start_hour).map(|v| v.to_string()).unwrap_or_default(),
            start_minute: cfg.and_then(|c| c.start_minute).map(|v| v.to_string()).unwrap_or_default(),
            end_year: cfg.and_then(|c| c.end_year).map(|v| v.to_string()).unwrap_or_default(),
            end_month: cfg.and_then(|c| c.end_month).map(|v| v.to_string()).unwrap_or_default(),
            end_day: cfg.and_then(|c| c.end_day).map(|v| v.to_string()).unwrap_or_default(),
            end_hour: cfg.and_then(|c| c.end_hour).map(|v| v.to_string()).unwrap_or_default(),
            end_minute: cfg.and_then(|c| c.end_minute).map(|v| v.to_string()).unwrap_or_default(),

            output_dir: cfg.map(|c| opt_str(&c.output_dir)).unwrap_or_default(),
            output_mode: mode,
            mono_filename: cfg.map(|c| opt_str(&c.mono_filename)).unwrap_or_default(),

            progress: ProgressState::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            extract_handle: None,
        }
    }

    pub fn field_count(&self) -> usize {
        if self.output_mode == OutputMode::Monolithic {
            16
        } else {
            15
        }
    }

    pub fn field_value(&self, idx: usize) -> &str {
        match idx {
            0 => &self.bucket,
            1 => &self.prefix,
            2 => &self.region,
            3 => &self.source,
            4 => &self.start_year,
            5 => &self.start_month,
            6 => &self.start_day,
            7 => &self.start_hour,
            8 => &self.start_minute,
            9 => &self.end_year,
            10 => &self.end_month,
            11 => &self.end_day,
            12 => &self.end_hour,
            13 => &self.end_minute,
            14 => &self.output_dir,
            15 => "", // radio, no text value
            16 => &self.mono_filename,
            _ => "",
        }
    }

    pub fn field_value_mut(&mut self, idx: usize) -> &mut String {
        match idx {
            0 => &mut self.bucket,
            1 => &mut self.prefix,
            2 => &mut self.region,
            3 => &mut self.source,
            4 => &mut self.start_year,
            5 => &mut self.start_month,
            6 => &mut self.start_day,
            7 => &mut self.start_hour,
            8 => &mut self.start_minute,
            9 => &mut self.end_year,
            10 => &mut self.end_month,
            11 => &mut self.end_day,
            12 => &mut self.end_hour,
            13 => &mut self.end_minute,
            14 => &mut self.output_dir,
            15 => panic!("radio has no value"),
            16 => &mut self.mono_filename,
            _ => panic!("invalid field"),
        }
    }

    pub fn is_number_field(&self, idx: usize) -> bool {
        matches!(idx, 4..=13)
    }

    pub fn focus_fits(&self, idx: usize) -> bool {
        if self.output_mode != OutputMode::Monolithic && idx == 16 {
            return false;
        }
        idx <= self.field_count()
    }
}

pub type SharedState = Arc<RwLock<AppState>>;

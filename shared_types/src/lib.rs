use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[cfg(feature = "ssr")]
use std::io;

#[cfg(feature = "ssr")]
use rand::Rng;

#[cfg(feature = "ssr")]
pub struct ZeroFillStrategy;

#[cfg(feature = "ssr")]
impl io::Read for ZeroFillStrategy {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        buf.fill(0);
        Ok(buf.len())
    }
}

#[cfg(feature = "ssr")]
pub struct RandomFillStrategy {
    rng: rand::rngs::ThreadRng,
}

#[cfg(feature = "ssr")]
impl RandomFillStrategy {
    pub fn new() -> Self {
        Self { rng: rand::rng() }
    }
}

#[cfg(feature = "ssr")]
impl io::Read for RandomFillStrategy {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.rng.fill(buf);
        Ok(buf.len())
    }
}

#[cfg(feature = "ssr")]
pub struct UnsupportedFillReader {
    message: &'static str,
}

#[cfg(feature = "ssr")]
impl UnsupportedFillReader {
    pub fn new(message: &'static str) -> Self {
        Self { message }
    }
}

#[cfg(feature = "ssr")]
impl io::Read for UnsupportedFillReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::Other, self.message))
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub enum DiskType {
    HDD,
    SSD,
    NVMe,
    SDCard,
    USB,
    Unknown,
}

impl std::fmt::Display for DiskType {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DiskType::HDD => write!(f, "HDD"),
            DiskType::SSD => write!(f, "SSD"),
            DiskType::NVMe => write!(f, "NVMe"),
            DiskType::SDCard => write!(f, "SD Card"),
            DiskType::USB => write!(f, "USB"),
            DiskType::Unknown => write!(f, "Unknown"),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Disk {
    pub serial: Option<String>,
    pub name: String,
    pub size: u64,
    pub dev_path: PathBuf,
    pub mounted: bool,
    pub mount_path: Option<Vec<String>>,
    pub is_removable: bool,
    pub disk_type: DiskType,
    pub phy_block_size: u32,
    pub logical_block_size: u32,
    pub optimal_io_size: u32,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
pub enum ErasureAlgorithm {
    ZeroFill,
    RandomFill,
    PatternFill(PathBuf),
    LuaScript(PathBuf),
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
pub struct ErasureStep {
    pub passes: u32,
    pub algorithm: ErasureAlgorithm,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
pub struct ErasureProfile {
    pub name: String,
    pub description: String,
    pub steps: Vec<ErasureStep>,
}

impl ErasureProfile {
    pub fn new(name: String, description: String, steps: Vec<ErasureStep>) -> Self {
        Self {
            name,
            description,
            steps,
        }
    }
}

#[cfg(feature = "ssr")]
impl ErasureAlgorithm {
    pub fn to_fill_reader(&self) -> Box<dyn io::Read> {
        match self {
            ErasureAlgorithm::ZeroFill => Box::new(ZeroFillStrategy),
            ErasureAlgorithm::RandomFill => Box::new(RandomFillStrategy::new()),
            ErasureAlgorithm::PatternFill(_) => {
                Box::new(UnsupportedFillReader::new("PatternFill not implemented"))
            }
            ErasureAlgorithm::LuaScript(_) => {
                Box::new(UnsupportedFillReader::new("LuaScript not implemented"))
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
pub enum ErasureStatus {
    /// Erasure is in progress
    InProgress,
    /// Erasure completed successfully
    Completed,
    /// Erasure failed
    Failed,
    /// Erasure was stopped by user
    Stopped,
}

impl std::fmt::Display for ErasureStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErasureStatus::InProgress => write!(f, "In Progress"),
            ErasureStatus::Completed => write!(f, "Completed"),
            ErasureStatus::Failed => write!(f, "Failed"),
            ErasureStatus::Stopped => write!(f, "Stopped"),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct ProgressEvent {
    pub status: ErasureStatus,
    pub progress: u8,
    pub message: String,
    pub step: u32,
    pub total_steps: u32,
    #[serde(default)]
    pub current_speed_bps: Option<u64>,
}

impl ProgressEvent {
    pub fn new(
        status: ErasureStatus,
        progress: u8,
        message: String,
        step: u32,
        total_steps: u32,
        current_speed_bps: Option<u64>,
    ) -> Self {
        Self {
            status,
            progress,
            message,
            step,
            total_steps,
            current_speed_bps,
        }
    }
}

// Represents a running or finished task, saved in the database
// Contains all the data required to build a pdf report
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
pub struct ErasureTask {
    pub id: String,
    pub disk: Disk,
    pub profile: ErasureProfile,
    pub status: ErasureStatus,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub progress: u8, // 0-100
    #[serde(default)]
    pub current_speed_bps: Option<u64>,
}

#[derive(Debug, Hash, PartialEq, Eq)]
pub enum ProfileError {
    InvalidName,
    InvalidPasses,
    StorageError(String),
    SerializationError(String),
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileError::InvalidName => write!(f, "Profile name cannot be empty"),
            ProfileError::InvalidPasses => write!(f, "Number of passes must be greater than zero"),
            ProfileError::StorageError(e) => write!(f, "Failed to access storage: {}", e),
            ProfileError::SerializationError(e) => write!(f, "Failed to serialize profile: {}", e),
        }
    }
}
impl std::error::Error for ProfileError {}

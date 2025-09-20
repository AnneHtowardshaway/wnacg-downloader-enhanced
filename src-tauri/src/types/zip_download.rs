use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ZipDownloadInfo {
    pub comic_id: i64,
    pub zip_urls: Vec<ZipDownloadUrl>,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ZipDownloadUrl {
    pub name: String,        // "本地下載一", "本地下載二"
    pub url: String,         // 完整下载链接
    pub is_available: bool,  // 是否可用
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ZipDownloadTask {
    pub comic_id: i64,
    pub comic_title: String,
    pub zip_url: String,
    pub file_name: String,
    pub state: ZipDownloadState,
    pub progress: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum ZipDownloadState {
    Pending,
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

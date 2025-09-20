use std::{
    collections::HashMap,
    sync::{
        atomic::AtomicU64,
        Arc,
    },
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context};
use parking_lot::RwLock;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;
use tokio::{
    sync::{watch, Semaphore},
};

use crate::{
    config::Config,
    events::ZipDownloadEvent,
    types::{ZipDownloadInfo, ZipDownloadState, ZipDownloadTask},
    wnacg_client::WnacgClient,
};

/// ZIP下载管理器
/// 
/// 支持并发下载多个ZIP文件，管理链接有效期，自动重新获取过期链接
#[derive(Clone)]
pub struct ZipDownloadManager {
    app: AppHandle,
    wnacg_client: WnacgClient,
    zip_sem: Arc<Semaphore>,
    download_tasks: Arc<RwLock<HashMap<i64, ZipDownloadTaskHandle>>>,
    link_cache: Arc<RwLock<HashMap<i64, (ZipDownloadInfo, Instant)>>>,
}

/// ZIP下载任务句柄
#[derive(Clone)]
struct ZipDownloadTaskHandle {
    task: ZipDownloadTask,
    state_sender: watch::Sender<ZipDownloadState>,
    downloaded_bytes: Arc<AtomicU64>,
    total_bytes: Arc<AtomicU64>,
    progress_sender: watch::Sender<f64>,
}

impl ZipDownloadManager {
    pub fn new(app: &AppHandle, wnacg_client: WnacgClient) -> Self {
        let manager = ZipDownloadManager {
            app: app.clone(),
            wnacg_client,
            zip_sem: Arc::new(Semaphore::new(3)), // 最多同时下载3个ZIP文件
            download_tasks: Arc::new(RwLock::new(HashMap::new())),
            link_cache: Arc::new(RwLock::new(HashMap::new())),
        };

        // 启动链接缓存清理任务
        tauri::async_runtime::spawn(manager.clone().cleanup_expired_links());

        manager
    }

    /// 添加ZIP下载任务到队列
    pub async fn add_download_task(
        &self,
        comic_id: i64,
        comic_title: String,
        preferred_source: Option<String>, // 优先选择的下载源名称，如"本地下載一"
    ) -> anyhow::Result<()> {
        tracing::info!("开始添加ZIP下载任务: comic_id={}, comic_title={}, preferred_source={:?}", 
                       comic_id, comic_title, preferred_source);
        
        // 检查是否已有相同任务
        {
            let tasks = self.download_tasks.read();
            if let Some(existing_task) = tasks.get(&comic_id) {
                let state = *existing_task.state_sender.borrow();
                if matches!(state, ZipDownloadState::Pending | ZipDownloadState::Downloading) {
                    tracing::warn!("漫画ID为`{comic_id}`的ZIP下载任务已存在，状态: {:?}", state);
                    return Err(anyhow!("漫画ID为`{comic_id}`的ZIP下载任务已存在"));
                }
            }
        }

        // 获取ZIP下载信息
        tracing::info!("开始获取ZIP下载信息: comic_id={}", comic_id);
        let zip_info = self.get_or_fetch_zip_info(comic_id).await?;
        tracing::info!("获取ZIP下载信息成功: {:?}", zip_info);
        
        // 选择下载源
        let zip_url = if let Some(preferred) = preferred_source {
            tracing::info!("尝试选择优先下载源: {}", preferred);
            zip_info.zip_urls
                .iter()
                .find(|url| url.name == preferred && url.is_available)
                .map(|url| url.url.clone())
                .or_else(|| {
                    tracing::info!("优先下载源不可用，尝试其他可用源");
                    zip_info.zip_urls
                        .iter()
                        .find(|url| url.is_available)
                        .map(|url| url.url.clone())
                })
        } else {
            tracing::info!("没有指定优先下载源，选择第一个可用源");
            zip_info.zip_urls
                .iter()
                .find(|url| url.is_available)
                .map(|url| url.url.clone())
        };

        let zip_url = zip_url.ok_or_else(|| {
            tracing::error!("没有可用的ZIP下载链接，可用链接: {:?}", zip_info.zip_urls);
            anyhow!("没有可用的ZIP下载链接")
        })?;
        
        tracing::info!("选择的ZIP下载链接: {}", zip_url);

        // 创建下载任务
        let task = ZipDownloadTask {
            comic_id,
            comic_title: comic_title.clone(),
            zip_url,
            file_name: zip_info.file_name,
            state: ZipDownloadState::Pending,
            progress: 0.0,
            downloaded_bytes: 0,
            total_bytes: 0,
        };

        tracing::info!("创建ZIP下载任务: {:?}", task);

        let (state_sender, _) = watch::channel(ZipDownloadState::Pending);
        let (progress_sender, _) = watch::channel(0.0);

        let task_handle = ZipDownloadTaskHandle {
            task: task.clone(),
            state_sender,
            downloaded_bytes: Arc::new(AtomicU64::new(0)),
            total_bytes: Arc::new(AtomicU64::new(0)),
            progress_sender,
        };

        // 添加到任务列表
        {
            let mut tasks = self.download_tasks.write();
            tasks.insert(comic_id, task_handle.clone());
            tracing::info!("ZIP下载任务已添加到任务列表: comic_id={}", comic_id);
        }

        // 启动下载任务
        tracing::info!("启动ZIP下载任务: comic_id={}", comic_id);
        tauri::async_runtime::spawn(self.clone().process_zip_download_task(task_handle));

        tracing::info!("ZIP下载任务添加完成: comic_id={}", comic_id);
        Ok(())
    }

    /// 获取或重新获取ZIP下载信息
    async fn get_or_fetch_zip_info(&self, comic_id: i64) -> anyhow::Result<ZipDownloadInfo> {
        // 检查缓存
        {
            let cache = self.link_cache.read();
            if let Some((zip_info, cached_time)) = cache.get(&comic_id) {
                // 如果缓存未过期（1分钟内），直接返回
                if cached_time.elapsed() < Duration::from_secs(60) {
                    return Ok(zip_info.clone());
                }
            }
        }

        // 缓存过期或不存在，重新获取
        let zip_info = self.wnacg_client.get_zip_download_info(comic_id).await?;
        
        // 更新缓存
        {
            let mut cache = self.link_cache.write();
            cache.insert(comic_id, (zip_info.clone(), Instant::now()));
        }

        Ok(zip_info)
    }

    /// 处理ZIP下载任务
    async fn process_zip_download_task(self, task_handle: ZipDownloadTaskHandle) {
        let comic_id = task_handle.task.comic_id;
        
        // 获取信号量许可
        let _permit = match self.zip_sem.acquire().await {
            Ok(permit) => permit,
            Err(_) => {
                tracing::error!("ZIP下载信号量已关闭");
                return;
            }
        };

        // 更新状态为下载中
        let _ = task_handle.state_sender.send(ZipDownloadState::Downloading);

        // 发送开始下载事件
        tracing::info!("发送ZIP下载开始事件: comic_id={}, comic_title={}", 
                       comic_id, task_handle.task.comic_title);
        let _ = ZipDownloadEvent::Start {
            comic_id,
            comic_title: task_handle.task.comic_title.clone(),
        }
        .emit(&self.app);

        // 执行下载
        match self.download_zip_file(&task_handle).await {
            Ok(file_path) => {
                // 下载成功
                let _ = task_handle.state_sender.send(ZipDownloadState::Completed);
                
                // 发送完成事件
                let _ = ZipDownloadEvent::Completed {
                    comic_id,
                    file_path,
                }
                .emit(&self.app);
            }
            Err(err) => {
                // 下载失败
                tracing::error!("ZIP下载失败: {}", err);
                let _ = task_handle.state_sender.send(ZipDownloadState::Failed);
                
                // 发送失败事件
                let _ = ZipDownloadEvent::Failed {
                    comic_id,
                    error: err.to_string(),
                }
                .emit(&self.app);
            }
        }

        // 从任务列表中移除
        {
            let mut tasks = self.download_tasks.write();
            tasks.remove(&comic_id);
        }
    }

    /// 下载ZIP文件
    async fn download_zip_file(&self, task_handle: &ZipDownloadTaskHandle) -> anyhow::Result<String> {
        // 发送开始下载的进度事件
        let _ = ZipDownloadEvent::Progress {
            comic_id: task_handle.task.comic_id,
            progress: 0.0,
            downloaded_bytes: 0,
            total_bytes: 0,
        }
        .emit(&self.app);
        
        let zip_data = self.wnacg_client.download_zip(&task_handle.task.zip_url).await?;
        
        // 更新总字节数
        let total_bytes = zip_data.len() as u64;
        task_handle.total_bytes.store(total_bytes, std::sync::atomic::Ordering::Relaxed);
        
        // 发送下载中的进度事件
        let _ = ZipDownloadEvent::Progress {
            comic_id: task_handle.task.comic_id,
            progress: 50.0,
            downloaded_bytes: 0,
            total_bytes,
        }
        .emit(&self.app);
        
        // 获取下载目录
        let config = self.app.state::<RwLock<Config>>();
        let download_dir = config.read().download_dir.clone();
        let zip_dir = download_dir.join("ZIP下载");
        std::fs::create_dir_all(&zip_dir)
            .context("创建ZIP下载目录失败")?;
        
        // 生成文件名
        let file_name = format!("{}.zip", task_handle.task.comic_title);
        let zip_path = zip_dir.join(&file_name);
        
        // 保存文件
        std::fs::write(&zip_path, &zip_data)
            .context("保存ZIP文件失败")?;
        
        // 更新下载字节数和进度
        task_handle.downloaded_bytes.store(total_bytes, std::sync::atomic::Ordering::Relaxed);
        let _ = task_handle.progress_sender.send(100.0);
        
        // 发送完成进度事件
        let _ = ZipDownloadEvent::Progress {
            comic_id: task_handle.task.comic_id,
            progress: 100.0,
            downloaded_bytes: total_bytes,
            total_bytes,
        }
        .emit(&self.app);
        
        tracing::info!("ZIP文件下载完成: {:?}", zip_path);
        Ok(zip_path.to_string_lossy().to_string())
    }

    /// 清理过期的链接缓存
    async fn cleanup_expired_links(self) {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            
            let now = Instant::now();
            let mut cache = self.link_cache.write();
            cache.retain(|_, (_, cached_time)| {
                now.duration_since(*cached_time) < Duration::from_secs(300) // 保留5分钟内的缓存
            });
        }
    }

    /// 获取所有ZIP下载任务
    pub fn get_download_tasks(&self) -> Vec<ZipDownloadTask> {
        let tasks = self.download_tasks.read();
        tasks.values().map(|handle| {
            let mut task = handle.task.clone();
            task.state = *handle.state_sender.borrow();
            task.progress = *handle.progress_sender.borrow();
            task.downloaded_bytes = handle.downloaded_bytes.load(std::sync::atomic::Ordering::Relaxed);
            task.total_bytes = handle.total_bytes.load(std::sync::atomic::Ordering::Relaxed);
            task
        }).collect()
    }

    /// 取消下载任务
    pub fn cancel_download_task(&self, comic_id: i64) -> anyhow::Result<()> {
        let tasks = self.download_tasks.read();
        if let Some(task_handle) = tasks.get(&comic_id) {
            let _ = task_handle.state_sender.send(ZipDownloadState::Cancelled);
            Ok(())
        } else {
            Err(anyhow!("未找到漫画ID为`{comic_id}`的ZIP下载任务"))
        }
    }
}

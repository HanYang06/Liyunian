//! image 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

impl ImageRuntime {
    /// 用默认配置创建工作池与空的每窗口缓存。
    ///
    /// # Errors
    ///
    /// 工作线程创建失败时返回 [`UiError`]。
    pub fn new() -> Result<Self, UiError> {
        Self::with_config(ImageRuntimeConfig::new())
    }

    /// 用给定配置创建工作池与空的每窗口缓存。
    ///
    /// # Errors
    ///
    /// 配置非法（并发不在 1..=32、尺寸/字节上限为 0）或工作线程创建失败时返回 [`UiError`]。
    pub fn with_config(config: ImageRuntimeConfig) -> Result<Self, UiError> {
        Self::create(config, GateSlot::default())
    }

    /// 测试专用：在工作池上安装一个可控解码闸门（仅 `test-support` 特性）。
    ///
    /// # Errors
    ///
    /// 配置非法或工作线程创建失败时返回 [`UiError`]。
    #[cfg(feature = "test-support")]
    pub fn with_test_gate(
        config: ImageRuntimeConfig,
        gate: ImageDecodeGate,
    ) -> Result<Self, UiError> {
        Self::create(config, Some(gate))
    }

    pub(super) fn create(config: ImageRuntimeConfig, gate: GateSlot) -> Result<Self, UiError> {
        config.validate()?;
        let (sender, completion_rx) = mpsc::channel();
        let shared = Arc::new(WorkerShared {
            queue: Mutex::new(JobQueue::default()),
            cv: Condvar::new(),
            sender,
            config,
            gate,
            wake: Mutex::new(None),
        });
        let mut workers = Vec::with_capacity(config.max_concurrent_decodes);
        for index in 0..config.max_concurrent_decodes {
            let worker_shared = Arc::clone(&shared);
            match thread::Builder::new()
                .name(format!("gelv-image-{index}"))
                .spawn(move || worker_loop(&worker_shared))
            {
                Ok(worker) => workers.push(worker),
                Err(error) => {
                    {
                        let mut queue = lock(&shared.queue);
                        queue.shutdown = true;
                        queue.jobs.clear();
                        shared.cv.notify_all();
                    }
                    for worker in workers {
                        let _ = worker.join();
                    }
                    return Err(UiError::new(format!("创建图像解码工作线程失败：{error}")));
                }
            }
        }
        Ok(Self {
            config,
            shared,
            completion_rx,
            workers,
            handles: Vec::new(),
            free_slots: Vec::new(),
            inflight: HashMap::new(),
            cache: Cache::default(),
            failures: HashSet::new(),
            next_job_id: 0,
        })
    }

    /// 当前配置（只读副本）。
    #[must_use]
    pub const fn config(&self) -> ImageRuntimeConfig {
        self.config
    }

    /// 安装解码完成唤醒回调（窗口适配层用）：后台任务把完成结果送入通道后调用。
    ///
    /// 回调在 worker 线程执行，必须是非阻塞的唤醒（如通知消息邮箱请求一帧），且不会改变
    /// `poll` 的语义；未安装时完成结果只等待下一次 `poll`。
    pub(crate) fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.shared.wake) = Some(wake);
    }

    /// 挂载一个 Image：创建句柄并立即从缓存/失败记录/进行中的同键请求决定初始状态。
    ///
    /// 缓存命中时句柄直接处于 [`ImageState::Loaded`] 并排入一次 [`ImageEvent::Load`]；
    /// 否则为 [`ImageState::Loading`] 并（在需要时）排队一个后台解码请求。
    #[must_use]
    pub fn mount(&mut self, source: ImageSource, options: ImageRequestOptions) -> ImageHandle {
        let index = if let Some(index) = self.free_slots.pop() {
            let slot = &mut self.handles[index];
            slot.generation = slot.generation.wrapping_add(1).max(1);
            slot.mounted = true;
            slot.visible = true;
            slot.source = Some(source);
            slot.options = options;
            slot.state = ImageState::Loading;
            slot.request = None;
            slot.job_id = None;
            slot.bitmap = None;
            slot.metadata = None;
            slot.event = None;
            index
        } else {
            let index = self.handles.len();
            self.handles.push(HandleSlot {
                generation: 1,
                mounted: true,
                visible: true,
                source: Some(source),
                options,
                state: ImageState::Loading,
                request: None,
                job_id: None,
                bitmap: None,
                metadata: None,
                event: None,
            });
            index
        };
        let handle = ImageHandle {
            index,
            generation: self.handles[index].generation,
        };
        self.start_request(index);
        handle
    }

    /// 卸载一个 Image：释放来源引用、取消未完成请求、解除缓存固定并丢弃未交付事件。
    ///
    /// 卸载后该句柄的所有查询返回 `None`/`false`，不会再收到任何回调事件。返回该句柄此前是否有效。
    pub fn unmount(&mut self, handle: ImageHandle) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        self.release_request(index);
        let slot = &mut self.handles[index];
        slot.mounted = false;
        slot.visible = false;
        slot.source = None;
        slot.state = ImageState::Empty;
        slot.event = None;
        self.free_slots.push(index);
        true
    }

    /// 切换来源（`None` 回到 empty）；旧请求被取消，旧结果与旧事件不会落到新来源。
    ///
    /// 传入与当前身份相同的来源是空操作（不重启请求、不重复交付事件）。返回句柄是否有效。
    pub fn set_source(&mut self, handle: ImageHandle, source: Option<ImageSource>) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        if self.handles[index].source == source {
            return true;
        }
        self.release_request(index);
        let slot = &mut self.handles[index];
        slot.source = source;
        slot.state = if slot.source.is_some() {
            ImageState::Loading
        } else {
            ImageState::Empty
        };
        if slot.visible && slot.source.is_some() {
            self.start_request(index);
        }
        true
    }

    /// 修改请求选项（密度/目标像素）；键变化时取消旧请求并重新开始。
    ///
    /// 与当前选项相同是空操作。返回句柄是否有效。
    pub fn set_request_options(
        &mut self,
        handle: ImageHandle,
        options: ImageRequestOptions,
    ) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        if self.handles[index].options == options {
            return true;
        }
        self.release_request(index);
        let slot = &mut self.handles[index];
        slot.options = options;
        slot.state = if slot.source.is_some() {
            ImageState::Loading
        } else {
            ImageState::Empty
        };
        if slot.visible && slot.source.is_some() {
            self.start_request(index);
        }
        true
    }

    /// 设置可见性：隐藏时取消请求、释放缓存固定并丢弃像素；再次可见时按缓存/解码重新请求。
    ///
    /// 隐藏不是交互状态，只是虚拟化回收/不可见时的取消路径。返回句柄是否有效。
    pub fn set_visible(&mut self, handle: ImageHandle, visible: bool) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        if self.handles[index].visible == visible {
            return true;
        }
        if !visible {
            self.release_request(index);
            let slot = &mut self.handles[index];
            slot.visible = false;
            slot.event = None;
            slot.state = if slot.source.is_some() {
                ImageState::Loading
            } else {
                ImageState::Empty
            };
            return true;
        }
        self.handles[index].visible = true;
        self.handles[index].state = if self.handles[index].source.is_some() {
            ImageState::Loading
        } else {
            ImageState::Empty
        };
        if self.handles[index].source.is_some() {
            self.start_request(index);
        }
        true
    }

    /// 查询句柄当前状态；句柄无效或已卸载时为 `None`。
    #[must_use]
    pub fn state(&self, handle: ImageHandle) -> Option<ImageState> {
        self.slot(handle).map(|slot| slot.state)
    }

    /// 查询已就绪位图（`Loaded` 时为 `Some`）；共享同一份引用计数缓冲。
    #[must_use]
    pub fn bitmap(&self, handle: ImageHandle) -> Option<ImageBitmap> {
        self.slot(handle).and_then(|slot| slot.bitmap.clone())
    }

    /// 查询已解码元数据（`Loaded` 时为 `Some`）。
    #[must_use]
    pub fn metadata(&self, handle: ImageHandle) -> Option<ImageMetadata> {
        self.slot(handle).and_then(|slot| slot.metadata)
    }

    /// 取走当前请求待交付的事件；每个请求最多一次，取走后再次调用为 `None`。
    pub fn take_event(&mut self, handle: ImageHandle) -> Option<ImageEvent> {
        let index = self.valid_index(handle)?;
        self.handles[index].event.take()
    }

    /// 轮询已完成的解码并应用到存活请求（非阻塞）。
    ///
    /// 不依赖事件循环；宿主可以在每帧调用。返回本次应用的完成数与变化句柄。
    pub fn poll(&mut self) -> ImagePoll {
        self.drain_completions(None)
    }

    /// 最多等待 `timeout` 让至少一个解码完成，再排空其余完成（测试/无事件循环宿主用）。
    ///
    /// 超时未完成时返回空摘要；这不是轮询的必需路径，普通渲染循环使用 [`poll`](Self::poll)。
    pub fn poll_wait(&mut self, timeout: Duration) -> ImagePoll {
        match self.completion_rx.recv_timeout(timeout) {
            Ok(first) => self.drain_completions(Some(first)),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => ImagePoll::default(),
        }
    }

    /// 当前缓存的已解码字节总数（显示中的固定条目也计入）。
    #[must_use]
    pub const fn cache_bytes(&self) -> usize {
        self.cache.total_bytes
    }

    /// 当前缓存条目数。
    #[must_use]
    pub fn cache_entry_count(&self) -> usize {
        self.cache.entries.len()
    }

    /// 某个来源 + 请求选项是否命中已解码缓存（不改变 LRU 顺序）。
    #[must_use]
    pub fn is_cached(&self, source: &ImageSource, options: ImageRequestOptions) -> bool {
        let key = request_key(source, options);
        self.cache.entries.contains_key(&key)
    }

    /// 读取已缓存元数据（布局前可查询固有尺寸，不改变 LRU 顺序）。
    #[must_use]
    pub fn cached_metadata(
        &self,
        source: &ImageSource,
        options: ImageRequestOptions,
    ) -> Option<ImageMetadata> {
        let key = request_key(source, options);
        self.cache.entries.get(&key).map(|entry| entry.metadata)
    }

    /// 清空未被显示固定（`pins == 0`）的缓存条目；返回移除的条目数。
    ///
    /// 显示中的条目固定不淘汰，仍由对应 Image 在卸载/隐藏/切换时释放；宿主退出登录等隐私清空
    /// 场景应先卸载 Image 再调用本方法（或使用 [`clear`](Self::clear)）。
    pub fn clear_cache(&mut self) -> usize {
        let before = self.cache.entries.len();
        self.cache.entries.retain(|_, entry| entry.pins > 0);
        self.cache.total_bytes = self.cache.entries.values().map(|entry| entry.bytes).sum();
        before - self.cache.entries.len()
    }

    /// 清除全部失败记录；返回被清除的来源数。之后同一坏来源会重新请求解码。
    pub fn clear_failures(&mut self) -> usize {
        let count = self.failures.len();
        self.failures.clear();
        count
    }

    /// 清空可清空的缓存并清除全部失败记录；返回移除的缓存条目数。
    pub fn clear(&mut self) -> usize {
        let removed = self.clear_cache();
        self.failures.clear();
        removed
    }

    pub(super) fn valid_index(&self, handle: ImageHandle) -> Option<usize> {
        let slot = self.handles.get(handle.index)?;
        (slot.mounted && slot.generation == handle.generation).then_some(handle.index)
    }

    pub(super) fn slot(&self, handle: ImageHandle) -> Option<&HandleSlot> {
        let slot = self.handles.get(handle.index)?;
        (slot.mounted && slot.generation == handle.generation).then_some(slot)
    }

    /// 开始（或从缓存/失败记录/进行中请求解析）当前槽位的请求。调用前旧请求必须已释放。
    ///
    /// 四种分支（失败记录、缓存命中、合并到进行中请求、新建请求）在一个入口里按优先级线性排列，
    /// 拆成多个辅助函数会让状态释放/订阅的先后更难核对，因此整体放行 `too_many_lines`。
    #[allow(clippy::too_many_lines)]
    pub(super) fn start_request(&mut self, index: usize) {
        let Some(slot) = self.handles.get(index) else {
            return;
        };
        if !slot.mounted || !slot.visible {
            return;
        }
        let Some(source) = slot.source.clone() else {
            self.handles[index].state = ImageState::Empty;
            return;
        };
        let options = slot.options;
        let source_key = SourceKey {
            id: source.id().to_owned(),
            version: source.version(),
        };
        if self.failures.contains(&source_key) {
            let slot = &mut self.handles[index];
            slot.state = ImageState::Error;
            slot.event = Some(ImageEvent::Error);
            slot.request = None;
            slot.job_id = None;
            slot.bitmap = None;
            slot.metadata = None;
            return;
        }
        let key = request_key(&source, options);
        if let Some((bitmap, metadata)) = self.cache.touch(&key) {
            self.cache.pin(&key);
            let slot = &mut self.handles[index];
            slot.state = ImageState::Loaded;
            slot.bitmap = Some(bitmap);
            slot.metadata = Some(metadata);
            slot.request = Some(key);
            slot.job_id = None;
            slot.event = Some(ImageEvent::Load);
            self.evict_to_budget();
            return;
        }
        if let Some(inflight) = self.inflight.get_mut(&key) {
            inflight.subscribers.push(index);
            let job_id = inflight.job_id;
            let slot = &mut self.handles[index];
            slot.state = ImageState::Loading;
            slot.request = Some(key);
            slot.job_id = Some(job_id);
            slot.bitmap = None;
            slot.metadata = None;
            slot.event = None;
            return;
        }
        let variant = source.variant_for_density(options.density()).clone();
        match variant.payload {
            VariantPayload::Decoded(bitmap) => {
                let logical_size = source.logical_size().unwrap_or_else(|| {
                    Size::new(
                        f64::from(bitmap.width()) / f64::from(variant.density),
                        f64::from(bitmap.height()) / f64::from(variant.density),
                    )
                });
                let metadata = ImageMetadata {
                    pixel_size: bitmap.pixel_size(),
                    logical_size,
                    density: variant.density,
                    format: None,
                };
                self.cache.insert(key.clone(), bitmap.clone(), metadata, 1);
                let slot = &mut self.handles[index];
                slot.state = ImageState::Loaded;
                slot.bitmap = Some(bitmap);
                slot.metadata = Some(metadata);
                slot.request = Some(key);
                slot.job_id = None;
                slot.event = Some(ImageEvent::Load);
                self.evict_to_budget();
            }
            VariantPayload::Encoded(bytes) => {
                let job_id = self.next_job_id;
                self.next_job_id = self.next_job_id.wrapping_add(1);
                let cancelled = Arc::new(AtomicBool::new(false));
                let job = Job {
                    id: job_id,
                    key: key.clone(),
                    source: source_key,
                    bytes,
                    density: variant.density,
                    declared_logical: source.logical_size(),
                    options,
                    cancelled: Arc::clone(&cancelled),
                };
                self.inflight.insert(
                    key.clone(),
                    InflightJob {
                        job_id,
                        subscribers: vec![index],
                        cancelled,
                    },
                );
                {
                    let slot = &mut self.handles[index];
                    slot.state = ImageState::Loading;
                    slot.request = Some(key);
                    slot.job_id = Some(job_id);
                    slot.bitmap = None;
                    slot.metadata = None;
                    slot.event = None;
                }
                {
                    let mut queue = lock(&self.shared.queue);
                    queue.jobs.push_back(job);
                    self.shared.cv.notify_one();
                }
            }
        }
    }

    /// 释放句柄当前的请求订阅、进行中/已完成像素、缓存固定与未交付事件（不改 `mounted`/`visible`）。
    pub(super) fn release_request(&mut self, index: usize) {
        let Some(slot) = self.handles.get(index) else {
            return;
        };
        let request = slot.request.clone();
        let job_id = slot.job_id;
        let was_loaded = slot.state == ImageState::Loaded;
        if let Some(key) = request {
            if let Some(job_id) = job_id
                && let Some(inflight) = self.inflight.get_mut(&key)
                && inflight.job_id == job_id
            {
                inflight
                    .subscribers
                    .retain(|&subscriber| subscriber != index);
                if inflight.subscribers.is_empty() {
                    inflight.cancelled.store(true, AtomicOrdering::Release);
                    self.inflight.remove(&key);
                }
            }
            if was_loaded {
                self.cache.unpin(&key);
            }
        }
        if let Some(slot) = self.handles.get_mut(index) {
            slot.request = None;
            slot.job_id = None;
            slot.bitmap = None;
            slot.metadata = None;
            slot.event = None;
        }
        if was_loaded {
            self.evict_to_budget();
        }
    }

    pub(super) fn drain_completions(&mut self, first: Option<CompletedJob>) -> ImagePoll {
        let mut report = ImagePoll::default();
        if let Some(completion) = first {
            apply_completion(self, completion, &mut report);
        }
        while let Ok(completion) = self.completion_rx.try_recv() {
            apply_completion(self, completion, &mut report);
        }
        report
    }

    /// 在未固定（`pins == 0`）条目中淘汰最久未使用的，直到回到字节预算内或无可淘汰项。
    pub(super) fn evict_to_budget(&mut self) {
        while self.cache.total_bytes > self.config.cache_byte_limit {
            let candidate = self
                .cache
                .entries
                .iter()
                .filter(|(_, entry)| entry.pins == 0)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone());
            let Some(key) = candidate else {
                break;
            };
            if let Some(entry) = self.cache.entries.remove(&key) {
                self.cache.total_bytes = self.cache.total_bytes.saturating_sub(entry.bytes);
            }
        }
    }
}

impl Drop for ImageRuntime {
    fn drop(&mut self) {
        {
            let mut queue = lock(&self.shared.queue);
            queue.shutdown = true;
            queue.jobs.clear();
            self.shared.cv.notify_all();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

// ---------- Image 节点、挂载协议与场景（crate 内；供运行时挂载、适配层绘制与后续 M5 组件） ----------

/// Image 节点的 crate 内描述（未来公开 Image 组件的原语表示，不进入公开 API）。
///
/// 对应 image-assets.md §3/§4/§8：来源句柄、适合模式、圆角 token、盒子规则（显式宽高或由来源/缓存
/// 元数据给出固有逻辑尺寸）、alt/装饰二选一属性，以及 on_load/on_error 消息槽位。语义树、错误图标
/// 与短文案由后续组件/语义任务叠加；本节点只携带与布局/绘制/回调相关的属性。
#[derive(Clone)]
pub(crate) struct ImageNode<M: Clone + 'static> {
    /// 来源；None 表示 Empty（保留盒子，不画占位）。
    pub(crate) source: Option<ImageSource>,
    /// 适合模式（默认 Cover）。
    pub(crate) fit: ImageFit,
    /// 圆角 token；None 表示直角（不裁剪圆角）。
    pub(crate) radius: Option<Token<Length>>,
    /// 显式宽（dp）；None 由固有逻辑尺寸决定。
    pub(crate) width: Option<f64>,
    /// 显式高（dp）；None 由固有逻辑尺寸决定。
    pub(crate) height: Option<f64>,
    /// 布局叶宽度规则（公开 `ImageView::width(SizeRule)`；None 时看 legacy `width`，都无则默认 Hug）。
    pub(crate) width_rule: Option<SizeRule>,
    /// 布局叶高度规则（公开 `ImageView::height(SizeRule)`；None 时看 legacy `height`，都无则默认 Hug）。
    pub(crate) height_rule: Option<SizeRule>,
    /// 信息性 alt（非空）；与 decorative 二选一。
    pub(crate) alt: Option<String>,
    /// 显式装饰性（对辅助技术隐藏）；与 alt 二选一。
    pub(crate) decorative: bool,
    /// loaded 首次成立时的消息；运行时或测试驱动取用。
    pub(crate) on_load: Option<M>,
    /// error 首次成立时的消息。
    pub(crate) on_error: Option<M>,
}

// 节点 builder 方法供本模块协议、测试与后续 M5 组件的 crate 内包装使用；当前批次部分方法只在
// 测试或后续任务消费，整体放行 dead_code。
#[allow(dead_code)]
impl<M: Clone + 'static> ImageNode<M> {
    /// 以来源构造 Image 节点：默认 Cover、无圆角、无显式尺寸、无回调；alt/装饰由调用方二选一。
    #[must_use]
    pub(crate) fn new(source: ImageSource) -> Self {
        Self {
            source: Some(source),
            fit: ImageFit::Cover,
            radius: None,
            width: None,
            height: None,
            width_rule: None,
            height_rule: None,
            alt: None,
            decorative: false,
            on_load: None,
            on_error: None,
        }
    }

    /// 无来源（Empty）的 Image 节点：保留调用方给出的盒子，不画占位，不产生语义节点。
    #[must_use]
    pub(crate) fn empty() -> Self {
        Self {
            source: None,
            fit: ImageFit::Cover,
            radius: None,
            width: None,
            height: None,
            width_rule: None,
            height_rule: None,
            alt: None,
            decorative: false,
            on_load: None,
            on_error: None,
        }
    }

    /// 设置适合模式。
    #[must_use]
    pub(crate) fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// 设置圆角 token。
    #[must_use]
    pub(crate) fn radius(mut self, radius: Token<Length>) -> Self {
        self.radius = Some(radius);
        self
    }

    /// 设置显式宽（dp；legacy/测试路径，清掉宽度规则）。
    #[must_use]
    pub(crate) fn width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self.width_rule = None;
        self
    }

    /// 设置显式高（dp；legacy/测试路径，清掉高度规则）。
    #[must_use]
    pub(crate) fn height(mut self, height: f64) -> Self {
        self.height = Some(height);
        self.height_rule = None;
        self
    }

    /// 设置布局叶宽度规则（公开低层原语 `ImageView::width`；`SizeRule` 闭集，规则优先于 legacy dp）。
    #[must_use]
    pub(crate) fn width_rule(mut self, rule: SizeRule) -> Self {
        self.width_rule = Some(rule);
        self.width = None;
        self
    }

    /// 设置布局叶高度规则（公开低层原语 `ImageView::height`）。
    #[must_use]
    pub(crate) fn height_rule(mut self, rule: SizeRule) -> Self {
        self.height_rule = Some(rule);
        self.height = None;
        self
    }

    /// 设置信息性 alt（非空文本）；同时清除装饰性声明。
    #[must_use]
    pub(crate) fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self.decorative = false;
        self
    }

    /// 声明为装饰性；同时清除 alt。
    #[must_use]
    pub(crate) fn decorative(mut self) -> Self {
        self.decorative = true;
        self.alt = None;
        self
    }

    /// 设置 loaded 回调消息。
    #[must_use]
    pub(crate) fn on_load(mut self, message: M) -> Self {
        self.on_load = Some(message);
        self
    }

    /// 设置 error 回调消息。
    #[must_use]
    pub(crate) fn on_error(mut self, message: M) -> Self {
        self.on_error = Some(message);
        self
    }

    /// 解析布局盒子（dp）：显式宽高优先；缺的边按固有逻辑尺寸等比补齐；无显式尺寸时取固有尺寸。
    ///
    /// 固有逻辑尺寸来自已缓存元数据（若已缓存）或来源声明（ImageSource::logical_size）；两者都没有
    /// 且宽高不完整时返回可读 UiError，不等待像素撑开布局（image-assets.md §3）。
    pub(crate) fn resolve_box(&self, cached: Option<ImageMetadata>) -> Result<Size, UiError> {
        let intrinsic = cached
            .map(ImageMetadata::logical_size)
            .or_else(|| self.source.as_ref().and_then(ImageSource::logical_size));
        let (width, height) = match (self.width, self.height, intrinsic) {
            (Some(width), Some(height), _) => (width, height),
            (Some(width), None, Some(size)) => (width, width * size.height / size.width),
            (None, Some(height), Some(size)) => (height * size.width / size.height, height),
            (None, None, Some(size)) => (size.width, size.height),
            _ => {
                return Err(UiError::new(
                    "Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源",
                ));
            }
        };
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Err(UiError::new(format!(
                "Image 的盒子宽高必须是有限正数，收到 {width}×{height}"
            )));
        }
        Ok(Size::new(width, height))
    }
}

impl<M: Clone + 'static> ElementNode<M> for ImageNode<M> {
    /// alt 二选一校验：没有非空 alt 也没有显式装饰性声明是作者用法错误（image-assets.md §8）。
    fn diagnostic(&self) -> Option<String> {
        if self.decorative
            || self
                .alt
                .as_deref()
                .is_some_and(|alt| !alt.trim().is_empty())
        {
            None
        } else {
            Some("Image 必须提供非空 alt 或显式声明为装饰性".to_owned())
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "image"
    }
}

/// 测试支持：构造一个 Image 根元素（ViewHost/ViewSession 真实窗口图像测试入口，仅 `test-support`）。
///
/// 正式公开的 `Image` 组件（M5 批 1）将提供契约 Builder 并重导出；本函数只是测试用的最小构造器：
/// 显式宽高、Cover、无圆角、装饰性、可选 on_load/on_error 消息。
#[cfg(feature = "test-support")]
pub fn test_image_element<M: Clone + 'static>(
    source: ImageSource,
    width: f64,
    height: f64,
    on_load: Option<M>,
    on_error: Option<M>,
) -> Element<M> {
    let mut node = ImageNode::<M>::new(source)
        .width(width)
        .height(height)
        .decorative();
    if let Some(message) = on_load {
        node = node.on_load(message);
    }
    if let Some(message) = on_error {
        node = node.on_error(message);
    }
    Element::from(node)
}

// ---------- 公开低层图像元素原语（供 M5 `Image` 组件包装） ----------

/// 低层公开图像元素原语：把来源、适合模式、圆角 token、尺寸规则与回调消息组成可直接嵌入
/// `Element<M>` 的图像叶，供 M5 `gelv_components` 的 `Image` 组件一对一转发。
///
/// - [`ImageView::new`]`(source, alt)` 是信息性图像（alt 经 [`AccessibleName`] 校验非空）；
///   [`ImageView::decorative`]`(source)` 声明装饰性（语义隐藏）。未提供非空 alt 且未声明装饰性时
///   `Element::validate()` 返回诊断「Image 必须提供非空 alt 或显式声明为装饰性」。
/// - `fit` 默认 `Cover`；`radius` 默认 `tokens::RADIUS_3`（与 component-api `Image` 默认一致）。
/// - `width`/`height` 接受闭集 [`SizeRule`]：默认 `Hug`（按来源固有逻辑尺寸；只在一侧为 `Fixed`/`Fill`
///   时另一侧按固有纵横比补齐）；`Fixed(token)` 为长度 token 解析后的 dp；`Fill(weight)` 在父布局的
///   有界约束内填充（`Fill` + 另一侧 `Hug` 时高度按实际宽度与纵横比、宽度 `Hug` + 高度 `Fill` 时取固有宽）。
///   两侧都 `Fixed` 或都 `Fill` 时不强制纵横比，由 `fit` 裁剪/留白。像素不参与加载后布局，盒子在
///   首帧 lowering（嵌套在布局容器内）或根挂载期确定；无法确定时返回可读 `UiError`。
/// - `on_load`/`on_error` 是每个来源请求至多一次的消息；切换来源/重建不重复交付，卸载/切源丢弃旧事件。
/// - 图像不可聚焦、不接收指针；`alt`/`decorative` 保存在节点属性，语义树（uia 运行时）后续消费。
///
/// 作为根元素与嵌套在 `HStack`/`VStack`/`Grid`/`Adaptive`/`SplitPane` 等布局容器内都受支持；
/// `ImageView` 本身不是组件层的 `Image`，页面经 `gelv_components` 使用后者。
#[derive(Clone)]
pub struct ImageView<M: Clone + 'static> {
    pub(super) node: ImageNode<M>,
}

impl<M: Clone + 'static> ImageView<M> {
    /// 信息性图像：`alt` 经 `AccessibleName` 校验非空（空/仅空白的字面量在 `From` 处 panic，动态文本
    /// 先用 `AccessibleName::new` 拿到可读 `UiError`）；默认圆角 `tokens::RADIUS_3`、`Cover`、`Hug`。
    #[must_use]
    pub fn new(source: ImageSource, alt: impl Into<AccessibleName>) -> Self {
        let alt = alt.into();
        Self {
            node: ImageNode::new(source)
                .alt(alt.as_str().to_owned())
                .radius(crate::tokens::RADIUS_3),
        }
    }

    /// 装饰性图像（对辅助技术隐藏；同时清掉 alt）；默认圆角 `tokens::RADIUS_3`、`Cover`、`Hug`。
    #[must_use]
    pub fn decorative(source: ImageSource) -> Self {
        Self {
            node: ImageNode::new(source)
                .decorative()
                .radius(crate::tokens::RADIUS_3),
        }
    }

    /// 设置适合模式（默认 `Cover`）。
    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.node.fit = fit;
        self
    }

    /// 设置圆角 token（默认 `tokens::RADIUS_3`；圆角同时裁剪内容与占位表面）。
    #[must_use]
    pub fn radius(mut self, radius: Token<Length>) -> Self {
        self.node.radius = Some(radius);
        self
    }

    /// 设置宽度规则（`SizeRule` 闭集：`Hug` 默认、`Fixed(token)`、`Fill(weight)`）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.node.width = None;
        self.node.width_rule = Some(rule);
        self
    }

    /// 设置高度规则（`SizeRule` 闭集：`Hug` 默认、`Fixed(token)`、`Fill(weight)`）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.node.height = None;
        self.node.height_rule = Some(rule);
        self
    }

    /// 设置 loaded 回调消息（每个来源请求至多一次）。
    #[must_use]
    pub fn on_load(mut self, message: M) -> Self {
        self.node.on_load = Some(message);
        self
    }

    /// 设置 error 回调消息（每个来源请求至多一次）。
    #[must_use]
    pub fn on_error(mut self, message: M) -> Self {
        self.node.on_error = Some(message);
        self
    }
}

/// 已加载来源固有逻辑尺寸的键：来源 id + version + 内容哈希（与 `ImageSource` 相等性同口径）。
pub(crate) type ImageIntrinsicKey = (String, u64, u64);

/// 取来源的固有尺寸键。
pub(crate) fn image_intrinsic_key(source: &ImageSource) -> ImageIntrinsicKey {
    (
        source.id().to_owned(),
        source.version(),
        source.content_hash(),
    )
}

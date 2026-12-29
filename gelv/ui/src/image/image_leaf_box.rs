//! image 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 把 Image 节点降为布局叶 Box（crate 内；runtime 的 `RuntimeHook::lower` 对 Image 元素调用）。
///
/// 盒子在 lowering 时确定，像素永不参与：`width_rule`/`height_rule`（公开 `ImageView` 的 `SizeRule`）
/// 或 legacy 显式 dp 优先；缺的一侧按固有纵横比补齐（一侧 `Fixed`/`Fill` 时另一侧 `Hug` 由纵横比给出）；
/// 都缺时取固有逻辑尺寸（`intrinsics` 为每窗口图像阶段报告的已缓存元数据逻辑尺寸，未命中退回
/// `ImageSource::logical_size()`）；仍缺失返回统一可读 `UiError`（「Image 无法确定布局盒子：请给
/// width/height 或提供带固有尺寸的来源」）。`Hug` 用 Box 的 Hug 规则与叶度量；`Fixed(token)` 直接
/// 交给 Box 的主题长度解析；`Fill(weight)` 交给父布局分配。
///
/// # Errors
///
/// 盒子无法确定（缺尺寸/纵横比/固有尺寸）或 legacy 显式 dp 非有限/非正时返回 `UiError`。
pub(crate) fn image_leaf_box<M: Clone + 'static>(
    node: &ImageNode<M>,
    theme: &Theme,
    intrinsics: &HashMap<ImageIntrinsicKey, Size>,
) -> Result<GelvBox, UiError> {
    let ctx = LayoutContext::new(theme, Size::new(0.0, 0.0));
    let intrinsic = node
        .source
        .as_ref()
        .and_then(|source| intrinsics.get(&image_intrinsic_key(source)).copied())
        .or_else(|| node.source.as_ref().and_then(ImageSource::logical_size))
        .filter(|size| size.width > 0.0 && size.height > 0.0);
    let ratio = intrinsic.map(|size| size.width / size.height);
    let width_axis = ImageAxis::resolve(node.width_rule, node.width, "宽")?;
    let height_axis = ImageAxis::resolve(node.height_rule, node.height, "高")?;
    let fixed_w = match width_axis {
        ImageAxis::FixedToken(token) => Some(ctx.length_dp(token)),
        ImageAxis::FixedDp(dp) => Some(dp),
        ImageAxis::Fill(_) | ImageAxis::Hug => None,
    };
    let fixed_h = match height_axis {
        ImageAxis::FixedToken(token) => Some(ctx.length_dp(token)),
        ImageAxis::FixedDp(dp) => Some(dp),
        ImageAxis::Fill(_) | ImageAxis::Hug => None,
    };
    let width_hug = matches!(width_axis, ImageAxis::Hug);
    let height_hug = matches!(height_axis, ImageAxis::Hug);
    let height_from_width = height_hug && !width_hug;
    if height_from_width && ratio.is_none() {
        return Err(image_box_missing());
    }
    let mut hug_w = None;
    if width_hug {
        let target = match fixed_h {
            Some(height) => height * ratio.ok_or_else(image_box_missing)?,
            None => intrinsic.ok_or_else(image_box_missing)?.width,
        };
        hug_w = Some(target);
    }
    let mut hug_h = None;
    if height_hug {
        if height_from_width {
            // 宽度是 Fixed/Fill：高度由 Box 传给叶度量的实际内容宽度按纵横比给出；hug_h 仅作回退。
            hug_h = intrinsic.map(|size| size.height);
        } else {
            let target = match fixed_w {
                Some(width) => width / ratio.ok_or_else(image_box_missing)?,
                None => intrinsic.ok_or_else(image_box_missing)?.height,
            };
            hug_h = Some(target);
        }
    }
    let box_rule = |axis: &ImageAxis| -> SizeRule {
        match axis {
            ImageAxis::FixedToken(token) => SizeRule::Fixed(*token),
            ImageAxis::Fill(weight) => SizeRule::Fill(*weight),
            ImageAxis::FixedDp(_) | ImageAxis::Hug => SizeRule::Hug,
        }
    };
    let leaf = ImageLeafMeasure {
        intrinsic,
        hug_w,
        hug_h,
        ratio,
        height_from_width,
    };
    let mut root = GelvBox::new();
    root.width = Some(box_rule(&width_axis));
    root.height = Some(box_rule(&height_axis));
    root.content = Some(Arc::new(leaf));
    Ok(root)
}

/// 根图像：把 `width_rule`/`height_rule` 换算为显式 dp，再交给 [`ImageNode::resolve_box`]。
///
/// 根没有父布局约束：`Fixed(token)` 取主题长度 dp、`Fill(_)` 取视口对应 dp、`Hug` 不设显式边（用
/// 固有尺寸或另一边的纵横比）；返回规则已清空的节点。布局叶不走这里（由 [`image_leaf_box`] 降为 Box）。
pub(crate) fn image_root_node<M: Clone + 'static>(
    node: &ImageNode<M>,
    theme: &Theme,
    viewport_dp: Size,
) -> ImageNode<M> {
    let ctx = LayoutContext::new(theme, viewport_dp);
    let mut out = node.clone();
    if let Some(rule) = node.width_rule {
        out.width = match rule {
            SizeRule::Fixed(token) => Some(ctx.length_dp(token)),
            SizeRule::Fill(_) => Some(viewport_dp.width),
            SizeRule::Hug => None,
        };
        out.width_rule = None;
    }
    if let Some(rule) = node.height_rule {
        out.height = match rule {
            SizeRule::Fixed(token) => Some(ctx.length_dp(token)),
            SizeRule::Fill(_) => Some(viewport_dp.height),
            SizeRule::Hug => None,
        };
        out.height_rule = None;
    }
    out
}

/// 一个已挂载 Image 的运行时接线：句柄、当前来源/选项、回调槽位与最近一次状态快照。
///
/// 生命周期：mount（挂载并按缓存/失败记录/进行中请求决定初始状态）→ sync（视图重建时按来源/
/// 选项/回调对账）→ 宿主每帧调用 ImageRuntime::poll 后调用 take_event（至多一次映射
/// on_load/on_error）→ 卸载/切源由 unmount/sync 取消旧请求；运行时保证旧事件不再交付。
/// 节点本身不持有运行时：每窗口一份 ImageRuntime 由调用方创建并传入（component-runtime §6.7）。
pub(crate) struct ImageMount<M: Clone + 'static> {
    pub(super) handle: Option<ImageHandle>,
    pub(super) source: Option<ImageSource>,
    pub(super) options: ImageRequestOptions,
    pub(super) on_load: Option<M>,
    pub(super) on_error: Option<M>,
    pub(super) state: ImageState,
}

// 挂载协议的取事件/可见性方法由宿主循环与后续运行时接线消费；当前批次部分由单元测试覆盖。
#[allow(dead_code)]
impl<M: Clone + 'static> ImageMount<M> {
    /// 按节点挂载一个 Image：有来源时向运行时 mount（缓存命中直接 Loaded，不经过 Loading 帧）；
    /// 无来源时保持 Empty，不分配句柄。options 通常由当前有效 UiScale 构造（density = effective）。
    pub(crate) fn mount(
        runtime: &mut ImageRuntime,
        node: &ImageNode<M>,
        options: ImageRequestOptions,
    ) -> Self {
        let mut mount = Self {
            handle: None,
            source: None,
            options,
            on_load: node.on_load.clone(),
            on_error: node.on_error.clone(),
            state: ImageState::Empty,
        };
        if let Some(source) = &node.source {
            let handle = runtime.mount(source.clone(), options);
            mount.handle = Some(handle);
            mount.source = Some(source.clone());
        }
        mount.refresh_state(runtime);
        mount
    }

    /// 视图重建时对账：来源切换走 set_source（旧请求取消、旧事件不落地、缓存命中直接 Loaded），
    /// 选项变化走 set_request_options，回调槽位更新为新节点的消息；相同来源/选项是空操作。
    pub(crate) fn sync(
        &mut self,
        runtime: &mut ImageRuntime,
        node: &ImageNode<M>,
        options: ImageRequestOptions,
    ) {
        self.on_load.clone_from(&node.on_load);
        self.on_error.clone_from(&node.on_error);
        match (self.handle, &node.source) {
            (Some(handle), Some(source)) => {
                if self.source.as_ref() != Some(source) {
                    runtime.set_source(handle, Some(source.clone()));
                    self.source = Some(source.clone());
                }
                if self.options != options {
                    runtime.set_request_options(handle, options);
                    self.options = options;
                }
            }
            (Some(handle), None) => {
                if self.source.is_some() {
                    runtime.set_source(handle, None);
                    self.source = None;
                }
                if self.options != options {
                    runtime.set_request_options(handle, options);
                    self.options = options;
                }
            }
            (None, Some(source)) => {
                let handle = runtime.mount(source.clone(), options);
                self.handle = Some(handle);
                self.source = Some(source.clone());
                self.options = options;
            }
            (None, None) => {
                self.source = None;
                self.options = options;
            }
        }
        self.refresh_state(runtime);
    }

    /// 可见性变化（虚拟化回收/隐藏）：隐藏取消请求并丢弃未交付事件；再次可见重新挂载请求。
    /// 返回句柄是否有效（无来源/空挂载返回 false）。
    pub(crate) fn set_visible(&mut self, runtime: &mut ImageRuntime, visible: bool) -> bool {
        let Some(handle) = self.handle else {
            return false;
        };
        let changed = runtime.set_visible(handle, visible);
        self.refresh_state(runtime);
        changed
    }

    /// 刷新状态快照（从运行时读回当前句柄状态；无句柄为 Empty）。
    pub(crate) fn refresh_state(&mut self, runtime: &ImageRuntime) {
        self.state = self
            .handle
            .and_then(|handle| runtime.state(handle))
            .unwrap_or(ImageState::Empty);
    }

    /// 取走本句柄当前请求的事件并映射为消息（Load → on_load、Error → on_error），至多一次。
    ///
    /// 事件已被取走或回调槽位为空时返回 None；同时刷新状态快照。调用前宿主应先 poll 运行时。
    pub(crate) fn take_event(&mut self, runtime: &mut ImageRuntime) -> Option<M> {
        let handle = self.handle?;
        self.refresh_state(runtime);
        match runtime.take_event(handle) {
            Some(ImageEvent::Load) => self.on_load.clone(),
            Some(ImageEvent::Error) => self.on_error.clone(),
            None => None,
        }
    }

    /// 卸载：取消未完成请求、丢弃未交付事件、解除缓存固定。
    pub(crate) fn unmount(mut self, runtime: &mut ImageRuntime) {
        if let Some(handle) = self.handle.take() {
            runtime.unmount(handle);
        }
        self.source = None;
        self.state = ImageState::Empty;
    }

    /// 最近一次状态快照（Empty/Loading/Loaded/Error）。
    pub(crate) fn state(&self) -> ImageState {
        self.state
    }

    /// 当前句柄（无来源时为 None）。
    pub(crate) fn handle(&self) -> Option<ImageHandle> {
        self.handle
    }

    /// 当前来源（无来源时为 None）。
    pub(crate) fn source(&self) -> Option<&ImageSource> {
        self.source.as_ref()
    }
}

/// Image 绘制场景：一组按绝对 dp 原点定位的图像项（测试绘制入口与后续运行时场景共用）。
#[derive(Clone)]
pub(crate) struct ImageScene {
    /// 图像项（按绘制顺序；每项有独立的盒子与状态）。
    pub(crate) items: Vec<ImageSceneItem>,
}

/// 场景中的一项：节点描述 + 盒子左上角（dp）+ 可选祖先裁剪矩形（dp，窗口坐标）。
#[derive(Clone)]
pub(crate) struct ImageSceneItem {
    /// Image 节点属性（无消息；测试/绘制场景用）。
    pub(crate) node: ImageNode<()>,
    /// 盒子左上角（dp，窗口坐标；与 Box 同一坐标体系）。
    pub(crate) origin: Point,
    /// 祖先裁剪矩形（dp，窗口坐标）；None 表示不裁剪。
    pub(crate) clip: Option<Rect>,
}

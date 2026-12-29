//! view 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 按状态层过渡的最早截止时间预约一次定时唤醒：在注入时钟到达截止时间而本帧尚未刷新时请求下一帧。
    ///
    /// 任务在每次渲染后由 `timer_generation` 换代失效；注入时钟未推进时不请求帧（只按剩余时间的小步长
    /// 轮询，最多 8ms 一次），窗口关闭/根视图释放后自动退出。
    pub(super) fn schedule_deadline(
        &self,
        deadline: Duration,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        let clock = Arc::clone(&self.clock);
        let weak = Rc::downgrade(&self.timer_generation);
        cx.spawn(async move |_view, cx: &mut gpui::AsyncApp| {
            while let Some(cell) = weak.upgrade() {
                if cell.get() != generation {
                    break;
                }
                let current = clock.now();
                if current >= deadline {
                    cx.update(gpui::App::refresh_windows);
                    break;
                }
                let remaining = deadline.saturating_sub(current);
                let sleep = remaining.min(Duration::from_millis(8));
                cx.background_executor().timer(sleep).await;
            }
        })
        .detach();
    }
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 图像根挂载/对账/轮询（每窗口一个 ImageRuntime + 单个 ImageMount<M>，身份路径 "/"）。
    ///
    /// 来源/选项/回调更新走 ImageStage 的 sync（相同为空操作）；视图移除时 unmount 并释放纹理。
    /// poll 把 ImageEvent::Load/Error 经 ImageMount 映射为 on_load/on_error 消息并经 MessageSender
    /// 入队（每个来源请求至多一次，由运行时保证），下一帧 step 处理并触发 update/view 重建。
    /// 解码完成由 ImageRuntime 的唤醒回调请求一帧（不忙轮询）；缓存命中挂载即 Loaded，无 Loading 帧。
    pub(super) fn sync_image_root(
        &mut self,
        image: Option<&crate::image::ImageNode<M>>,
        viewport_dp: crate::geometry::Size,
    ) -> Result<(), UiError> {
        let Some(node) = image else {
            // 根不是 Image 时不在这里清空阶段：布局内图像叶由 1.6 的 `sync_layout_images` 对账，
            // 根图像项（键 `root`）在非 Image 根的下一帧对账里因键集合不含它而被 unmount。
            return Ok(());
        };
        self.ensure_image_stage()?;
        // 根图像的 `ImageView::width/height(SizeRule)` 按主题与视口换算为显式 dp（`Fixed`→长度 token
        // dp、`Fill`→视口对应 dp、`Hug`→固有尺寸/纵横比），再交由 `show_root` 的 resolve_box。
        let node = crate::image::image_root_node(node, &self.theme, viewport_dp);
        let density = self.ui_scale.effective();
        let (messages, intrinsics, failed) = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_root(node, Point::new(0.0, 0.0), None, density)?;
            stage.poll();
            (
                stage.drain_messages(),
                stage.intrinsics().clone(),
                stage.failed_keys(),
            )
        };
        let failed: std::collections::BTreeSet<String> = failed
            .into_iter()
            .map(|key| if key == "root" { "/".to_owned() } else { key })
            .collect();
        self.core.borrow_mut().set_image_intrinsics(intrinsics);
        self.core.borrow_mut().set_image_failures(failed);
        // 帧内 send 不唤醒（去重）；本帧结束若队列仍有消息，render 末尾统一经唤醒泵预约下一帧，
        // step 才能处理 on_load/on_error 并触发 update/view 重建。
        let sender = self.core.borrow().sender();
        for message in messages {
            sender.send(message);
        }
        Ok(())
    }

    /// 惰性创建每窗口图像阶段并安装解码完成唤醒（根图像与布局内图像叶共用同一运行时/纹理缓存）。
    pub(super) fn ensure_image_stage(&mut self) -> Result<(), UiError> {
        if self.image_stage.is_none() {
            let stage = ImageStage::<M>::new(crate::image::ImageRuntimeConfig::new())?;
            if let Some(wake) = self.core.borrow().sender().frame_wake() {
                stage.set_wake(Arc::new(move || wake.request()));
            }
            self.image_stage = Some(stage);
        }
        Ok(())
    }

    /// 布局内图像叶对账/轮询（与根图像共用一个 `ImageStage`）：按身份路径 sync/挂载/unmount；盒子与
    /// 有效裁剪直接取运行时布局结果（与布局测量一致，加载状态与像素不改变盒子）；poll 把
    /// on_load/on_error 消息经 `MessageSender` 入队，帧末由唤醒泵预约下一帧。`items` 为空时卸载全部
    /// 布局图像叶（Text 根、无图像的布局根，以及从 Image 根切换过来时的根项）。
    pub(super) fn sync_layout_images(
        &mut self,
        items: &[crate::runtime::FrameImageItem<M>],
    ) -> Result<(), UiError> {
        if items.is_empty() && self.image_stage.is_none() {
            return Ok(());
        }
        self.ensure_image_stage()?;
        let density = self.ui_scale.effective();
        let (messages, intrinsics, failed) = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_layout(items, density)?;
            stage.poll();
            (
                stage.drain_messages(),
                stage.intrinsics().clone(),
                stage.failed_keys(),
            )
        };
        let failed: std::collections::BTreeSet<String> = failed.into_iter().collect();
        self.core.borrow_mut().set_image_intrinsics(intrinsics);
        self.core.borrow_mut().set_image_failures(failed);
        let sender = self.core.borrow().sender();
        for message in messages {
            sender.send(message);
        }
        Ok(())
    }

    /// 惰性构建排版字体目录（纯解析 `assets/fonts/`，首次文本根时一次）。
    pub(super) fn ensure_catalog(&mut self) -> Result<Arc<FontCatalog>, UiError> {
        if self.catalog.is_none() {
            let catalog = FontCatalog::from_bundled_dir(fonts::packaged_fonts_dir())
                .map_err(|error| UiError::new(format!("加载排版字体目录失败: {error}")))?;
            self.catalog = Some(Arc::new(catalog));
        }
        Ok(self
            .catalog
            .as_ref()
            .map(Arc::clone)
            .expect("字体目录刚刚构建"))
    }

    /// 为布局树里的 `Text` 叶构建 `TextLeafFactory`：先用 recording `TextShaper` 对每个文本做一次
    /// 自然排版记录全部簇/空串/省略号度量，再以 `RecordedShaper` 纯值快照驱动 `TextMeasure`。
    /// 主题/缩放/字体变化时每帧重建（快照只覆盖记录到的请求；未命中在排版时返回 `InvalidShape` 错误）。
    pub(super) fn build_text_factory(
        &mut self,
        window: &Window,
        texts: &[crate::typography::Text],
        catalog: &Arc<FontCatalog>,
    ) -> Result<crate::layout::TextLeafFactory, UiError> {
        // 与 `RenderContext::app_scale` 同一 f64 口径（见 `record_shaper` 的说明）。
        let app_scale = self.ui_scale.app_scale_f64(window.scale_factor());
        let trace: Rc<RefCell<Vec<ShapeTrace>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let mut shaper =
                TextShaper::from_window_recording(window, app_scale, Rc::clone(&trace));
            for text in texts {
                if let Err(error) = text.layout(&mut shaper, catalog, &self.theme, None) {
                    return Err(UiError::new(format!("文本叶预排版失败: {error}")));
                }
            }
        }
        let recorded: Arc<dyn crate::typography::MeasureShaper> =
            Arc::new(RecordedShaper::from_trace(&trace.borrow()));
        Ok(crate::layout::typography_text_factory(
            Arc::clone(catalog),
            self.theme.clone(),
            recorded,
        ))
    }

    /// （仅 `test-support`，性能基线用）在目标视口上执行一次完整布局/场景重建并返回耗时毫秒：
    /// 求值 → 文本预排版（`build_text_factory`）→ `layout_frame`（布局/场景/语义记录），与 `render` 的
    /// 布局段同口径，不绘制。调用后运行时视口停在目标视口，调用方须再刷新真实窗口恢复。
    #[cfg(feature = "test-support")]
    pub(crate) fn time_layout_reflow(
        &mut self,
        window: &Window,
        viewport_dp: crate::geometry::Size,
        now: Duration,
    ) -> Result<f64, UiError> {
        let started = std::time::Instant::now();
        for _pass in 0..crate::runtime::MAX_MOUNT_PASSES {
            self.core.borrow_mut().evaluate_live(now);
            let texts: Vec<crate::typography::Text> = self.core.borrow().live_texts().to_vec();
            let pass_catalog = if texts.is_empty() {
                None
            } else {
                Some(self.ensure_catalog()?)
            };
            let factory: Option<crate::layout::TextLeafFactory> = match &pass_catalog {
                Some(catalog) => Some(self.build_text_factory(window, &texts, catalog)?),
                None => None,
            };
            let needs = self
                .core
                .borrow_mut()
                .layout_frame(viewport_dp, factory.as_ref(), now)?;
            if !needs {
                break;
            }
        }
        Ok(started.elapsed().as_secs_f64() * 1000.0)
    }
}

/// 视图宿主交互入口：注册打包字体、打开真实窗口、安装消息唤醒泵，运行事件循环直到窗口关闭
/// 或运行时错误。
///
/// 打开成功时 `run` 返回后由调用方关闭消息邮箱（`sender.close()`）；窗口关闭路径 outcome 为
/// `None`，返回 `Ok(())`；运行时错误在根视图里写入 outcome 并 `cx.quit()`，返回 `Err`。
pub(crate) fn run_view_window<S: 'static, M: Clone + 'static>(
    parts: ViewHostParts<S, M>,
) -> Result<(), UiError> {
    let outcome: Rc<RefCell<Option<Result<(), UiError>>>> = Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    let sender_for_close = parts.sender.clone();
    let app_scale = parts.app_scale;
    let theme = parts.theme.clone();
    application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            // 唤醒泵：MessageSender::send（任意线程）→ futures 通道 → 前景任务 → refresh_windows。
            let (wake_tx, mut wake_rx) = mpsc::unbounded::<()>();
            parts.sender.install_wake(Arc::new(move || {
                let _ = wake_tx.unbounded_send(());
            }));
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                while wake_rx.recv().await.is_ok() {
                    cx.update(gpui::App::refresh_windows);
                }
            })
            .detach();
            let theme_for_window = theme.clone();
            let outcome_for_open = Rc::clone(&outcome);
            let options = window_options(cx, VIEW_WINDOW_TITLE);
            let opening = cx.open_window(options, move |window, cx| {
                super::super::app::place_silent_window(window);
                let ui_scale =
                    crate::metrics::UiScale::from_app_scale(window.scale_factor(), app_scale)
                        .unwrap_or(crate::metrics::UiScale::ONE);
                let clock = Arc::clone(&parts.clock);
                let theme = theme_for_window.clone();
                let outcome = Rc::clone(&outcome_for_open);
                let frames = Rc::new(Cell::new(0u64));
                let core = Rc::new(RefCell::new(RuntimeCore::new(parts)));
                cx.new(|cx| {
                    ViewRoot::new(core, theme, ui_scale, clock, outcome, frames, window, cx)
                })
            });
            let outcome_for_task = Rc::clone(&outcome);
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                if let Err(error) = opening.await {
                    *outcome_for_task.borrow_mut() =
                        Some(Err(UiError::new(format!("打开窗口失败: {error:#}"))));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    sender_for_close.close();
    let result = outcome.borrow_mut().take();
    result.unwrap_or(Ok(()))
}

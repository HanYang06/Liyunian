#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names
)]
//! 图像请求生命周期：后台解码、并发合并、取消与陈旧回调、缓存淘汰与固定、失败记录、事件至多一次。
//!
//! 用 `test-support` 的 [`ImageDecodeGate`] 把工作线程阻塞在真实解码之前，主线程继续运行；
//! 测试用带超时的条件变量等待与 `poll_wait(Duration::from_millis(..))` 驱动，不 sleep 长时。

use std::time::{Duration, Instant};

use gelv_ui::image::{
    ImageDecodeGate, ImageEvent, ImageHandle, ImageRequestOptions, ImageRuntime,
    ImageRuntimeConfig, ImageSource, ImageState, PixelSize,
};
use image::ImageEncoder as _;

/// 等待后台完成/闸门的宽松上限（只用来防死锁，不是测试延时）。
const TIMEOUT: Duration = Duration::from_secs(10);

/// 编码一个纯色 RGBA PNG。
fn solid_png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        rgba.extend_from_slice(&color);
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

/// 默认请求选项。
fn options() -> ImageRequestOptions {
    ImageRequestOptions::new()
}

/// 指定密度的请求选项。
fn density(scale: f32) -> ImageRequestOptions {
    ImageRequestOptions::new()
        .with_density(scale)
        .expect("合法密度")
}

/// 新建一个有效 PNG 来源。
fn png_source(id: &str, width: u32, height: u32, color: [u8; 4]) -> ImageSource {
    ImageSource::from_bytes(id, 1, solid_png(width, height, color)).expect("合法来源")
}

/// 新建一个坏来源（内容不是支持的图片）。
fn corrupt_source(id: &str) -> ImageSource {
    ImageSource::from_bytes(id, 1, b"not an image".to_vec()).expect("合法来源")
}

/// 句柄是否已经不再 Loading（None 表示已卸载）。
fn settled(state: Option<ImageState>) -> bool {
    !matches!(state, Some(ImageState::Loading))
}

/// 反复以短超时 poll，直到所有句柄不再 Loading，或超过总时限；返回是否全部落定。
fn wait_settled(runtime: &mut ImageRuntime, handles: &[ImageHandle], timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if handles.iter().all(|handle| settled(runtime.state(*handle))) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        runtime.poll_wait(Duration::from_millis(50));
    }
}

/// 挂载 → 解码 → 断言 Loaded，返回仍在运行时的句柄。
fn mount_and_load(
    runtime: &mut ImageRuntime,
    source: ImageSource,
    request: ImageRequestOptions,
) -> ImageHandle {
    let handle = runtime.mount(source, request);
    assert!(
        wait_settled(runtime, &[handle], TIMEOUT),
        "解码未在时限内完成"
    );
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    handle
}

#[test]
fn cache_hit_goes_straight_to_loaded_without_loading_flicker() {
    let source = png_source("cache-hit", 4, 4, [1, 2, 3, 255]);
    let mut runtime = ImageRuntime::new().expect("运行时");
    let first = mount_and_load(&mut runtime, source.clone(), options());
    assert_eq!(runtime.take_event(first), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(first), None);
    assert!(runtime.unmount(first));
    assert_eq!(
        runtime.cache_entry_count(),
        1,
        "卸载只解除固定，成功结果留在内存缓存"
    );
    assert!(runtime.is_cached(&source, options()));
    let metadata = runtime
        .cached_metadata(&source, options())
        .expect("缓存元数据可布局前查询");
    assert_eq!(metadata.pixel_size(), PixelSize::new(4, 4));

    // 同键再次挂载：立即 Loaded（不经过 Loading/占位），事件仍恰好一次。
    let second = runtime.mount(source.clone(), options());
    assert_eq!(
        runtime.state(second),
        Some(ImageState::Loaded),
        "缓存命中直接 loaded"
    );
    assert_eq!(
        runtime.take_event(second),
        Some(ImageEvent::Load),
        "来自缓存也交付一次 on_load"
    );
    assert_eq!(runtime.take_event(second), None);
    assert_eq!(
        runtime.bitmap(second).expect("位图").pixel_size(),
        PixelSize::new(4, 4)
    );
    assert_eq!(
        runtime
            .poll_wait(Duration::from_millis(50))
            .completed_jobs(),
        0,
        "缓存命中不排队解码"
    );
    assert_eq!(runtime.take_event(second), None, "普通重渲染不重复事件");
}

#[test]
fn lru_evicts_unpinned_entries_and_never_pinned_ones() {
    // 4×4 RGBA = 64 字节；上限 150 字节只能同时保留 2 个未固定条目。
    let config = ImageRuntimeConfig::new()
        .with_cache_byte_limit(150)
        .with_max_concurrent_decodes(1);
    let mut runtime = ImageRuntime::with_config(config).expect("配置");
    let a = png_source("a", 4, 4, [1, 0, 0, 255]);
    let b = png_source("b", 4, 4, [0, 1, 0, 255]);
    let c = png_source("c", 4, 4, [0, 0, 1, 255]);

    for source in [&a, &b] {
        let handle = mount_and_load(&mut runtime, source.clone(), options());
        assert!(runtime.unmount(handle));
    }
    assert_eq!(runtime.cache_bytes(), 128);
    // 再次命中 A：A 变为最近使用，B 最旧。
    let hit = runtime.mount(a.clone(), options());
    assert_eq!(runtime.state(hit), Some(ImageState::Loaded));
    assert!(runtime.unmount(hit));
    assert_eq!(runtime.cache_entry_count(), 2);

    // 载入 C（显示中固定）使总量 192 > 150：淘汰最旧的未固定条目 B，A/C 保留。
    let c_handle = mount_and_load(&mut runtime, c.clone(), options());
    assert!(runtime.is_cached(&a, options()));
    assert!(
        !runtime.is_cached(&b, options()),
        "LRU 应淘汰最久未使用的 B"
    );
    assert!(runtime.is_cached(&c, options()));
    assert_eq!(runtime.cache_bytes(), 128);
    assert_eq!(runtime.cache_entry_count(), 2);

    // 被淘汰的 B 再次需要时进入 Loading（占位），重新解码后再载入。
    let b_again = runtime.mount(b.clone(), options());
    assert_eq!(runtime.state(b_again), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[b_again], TIMEOUT));
    assert_eq!(runtime.state(b_again), Some(ImageState::Loaded));
    assert!(runtime.is_cached(&b, options()));
    assert!(
        !runtime.is_cached(&a, options()),
        "载入 B 时 A 已是最旧的未固定条目"
    );
    // B 与 C 都在显示中被固定，不参与淘汰；A 被淘汰后缓存回到预算内。
    assert!(runtime.is_cached(&c, options()));
    assert_eq!(runtime.cache_bytes(), 128);
    assert!(runtime.bitmap(c_handle).is_some());
    assert!(runtime.unmount(b_again));
    assert!(runtime.unmount(c_handle));
}

#[test]
fn pinned_entries_survive_eviction_and_release_on_unmount() {
    // 上限 100 字节：两个 64 字节条目已超预算，但显示中的条目必须固定。
    let config = ImageRuntimeConfig::new()
        .with_cache_byte_limit(100)
        .with_max_concurrent_decodes(2);
    let mut runtime = ImageRuntime::with_config(config).expect("配置");
    let a = png_source("pinned-a", 4, 4, [9, 0, 0, 255]);
    let b = png_source("pinned-b", 4, 4, [0, 9, 0, 255]);
    let c = png_source("pinned-c", 4, 4, [0, 0, 9, 255]);
    let ha = mount_and_load(&mut runtime, a.clone(), options());
    let hb = mount_and_load(&mut runtime, b.clone(), options());
    let hc = mount_and_load(&mut runtime, c.clone(), options());
    assert_eq!(runtime.cache_bytes(), 192);
    assert_eq!(runtime.cache_entry_count(), 3, "显示中的条目都不淘汰");
    for (handle, source) in [(ha, &a), (hb, &b), (hc, &c)] {
        assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
        assert!(runtime.bitmap(handle).is_some());
        assert!(runtime.is_cached(source, options()));
    }
    // Unmount B：解除固定后 B 是唯一的未固定条目，立即被淘汰回到预算内。
    assert!(runtime.unmount(hb));
    assert!(!runtime.is_cached(&b, options()));
    assert_eq!(runtime.cache_bytes(), 128);
    assert!(runtime.is_cached(&a, options()));
    assert!(runtime.is_cached(&c, options()));
    assert!(runtime.bitmap(ha).is_some(), "A 仍被显示固定");
    assert!(runtime.bitmap(hc).is_some(), "C 仍被显示固定");
    assert!(runtime.unmount(ha));
    assert!(runtime.unmount(hc));
}

#[test]
fn failures_are_recorded_by_source_identity_and_new_identity_retries() {
    let gate = ImageDecodeGate::new(); // 初始关闭，验证 worker 确实进入解码
    let mut runtime =
        ImageRuntime::with_test_gate(ImageRuntimeConfig::new(), gate.clone()).expect("运行时");
    let bad = corrupt_source("bad");
    let first = runtime.mount(bad.clone(), options());
    assert_eq!(runtime.state(first), Some(ImageState::Loading));
    assert!(gate.wait_reached(1, TIMEOUT));
    gate.release();
    assert!(wait_settled(&mut runtime, &[first], TIMEOUT));
    assert_eq!(runtime.state(first), Some(ImageState::Error));
    assert!(runtime.bitmap(first).is_none());
    assert_eq!(runtime.take_event(first), Some(ImageEvent::Error));
    assert_eq!(runtime.take_event(first), None);
    assert!(runtime.unmount(first));
    let reached_after_first = gate.reached();
    assert_eq!(reached_after_first, 1);

    // 同一来源 id+version：失败记录命中，立即 error，不再进入工作池。
    let repeat = runtime.mount(bad.clone(), options());
    assert_eq!(
        runtime.state(repeat),
        Some(ImageState::Error),
        "坏来源不重复解码"
    );
    assert_eq!(runtime.take_event(repeat), Some(ImageEvent::Error));
    assert_eq!(runtime.take_event(repeat), None);
    assert_eq!(
        runtime
            .poll_wait(Duration::from_millis(80))
            .completed_jobs(),
        0
    );
    assert_eq!(gate.reached(), reached_after_first, "失败记录阻止再次解码");
    assert!(runtime.unmount(repeat));

    // 同一 id 的新 version 是新的来源身份：会重新尝试并可以成功。
    let fixed = ImageSource::from_bytes("bad", 2, solid_png(4, 4, [4, 5, 6, 255])).expect("来源");
    let recovered = runtime.mount(fixed, options());
    assert_eq!(runtime.state(recovered), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[recovered], TIMEOUT));
    assert_eq!(runtime.state(recovered), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(recovered), Some(ImageEvent::Load));
    assert!(runtime.unmount(recovered));

    // 新 id 即使字节同样坏也会重新解码（失败不跨来源）。
    let other_bad = corrupt_source("bad-2");
    let new_id = runtime.mount(other_bad, options());
    assert_eq!(runtime.state(new_id), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[new_id], TIMEOUT));
    assert_eq!(runtime.state(new_id), Some(ImageState::Error));
    assert!(gate.reached() > reached_after_first);
    assert!(runtime.unmount(new_id));

    // 清空失败记录后，原坏来源会再次进入解码并进入 error。
    assert_eq!(runtime.clear_failures(), 2);
    let retried = runtime.mount(bad, options());
    assert_eq!(
        runtime.state(retried),
        Some(ImageState::Loading),
        "清空记录后应重新尝试"
    );
    assert!(wait_settled(&mut runtime, &[retried], TIMEOUT));
    assert_eq!(runtime.state(retried), Some(ImageState::Error));
    assert_eq!(runtime.take_event(retried), Some(ImageEvent::Error));
}

#[test]
fn same_key_requests_share_one_decode_and_cancel_is_independent() {
    let gate = ImageDecodeGate::new(); // 关闭：第一个解码被挡在闸门
    let config = ImageRuntimeConfig::new().with_max_concurrent_decodes(2);
    let mut runtime = ImageRuntime::with_test_gate(config, gate.clone()).expect("运行时");
    let shared = png_source("shared", 4, 4, [7, 8, 9, 255]);
    let h1 = runtime.mount(shared.clone(), options());
    let h2 = runtime.mount(shared.clone(), options());
    assert_eq!(runtime.state(h1), Some(ImageState::Loading));
    assert_eq!(runtime.state(h2), Some(ImageState::Loading));
    assert!(gate.wait_reached(1, TIMEOUT));
    assert_eq!(gate.reached(), 1, "同键并发请求只入队一次解码");

    // 取消其中一个（卸载）：共享解码的引用计数减一，不取消另一个。
    assert!(runtime.unmount(h1));
    assert_eq!(runtime.state(h1), None);
    assert_eq!(runtime.state(h2), Some(ImageState::Loading));
    gate.release();
    assert!(wait_settled(&mut runtime, &[h2], TIMEOUT));
    assert_eq!(runtime.state(h2), Some(ImageState::Loaded));
    assert_eq!(
        runtime.bitmap(h2).expect("位图").pixel_size(),
        PixelSize::new(4, 4)
    );
    assert_eq!(runtime.take_event(h2), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(h1), None, "卸载的句柄不接收事件");
    assert_eq!(gate.reached(), 1, "没有发生第二次解码");
    assert!(runtime.unmount(h2));

    // 不同请求选项（密度）是不同的请求键：两个解码各入队一次。
    gate.close();
    let other = png_source("other", 4, 4, [3, 2, 1, 255]);
    let h3 = runtime.mount(other.clone(), options());
    let h4 = runtime.mount(other, density(2.0));
    assert!(gate.wait_reached(3, TIMEOUT), "两个不同键应各进入一次解码");
    assert_eq!(gate.reached(), 3);
    gate.release();
    assert!(wait_settled(&mut runtime, &[h3, h4], TIMEOUT));
    assert_eq!(runtime.state(h3), Some(ImageState::Loaded));
    assert_eq!(runtime.state(h4), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(h3), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(h4), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(h3), None);
}

#[test]
fn cancelled_or_stale_results_never_reach_the_new_source() {
    let gate = ImageDecodeGate::new();
    let config = ImageRuntimeConfig::new().with_max_concurrent_decodes(2);
    let mut runtime = ImageRuntime::with_test_gate(config, gate.clone()).expect("运行时");
    let old = corrupt_source("old");
    let fresh = png_source("fresh", 4, 4, [11, 22, 33, 255]);
    let handle = runtime.mount(old.clone(), options());
    assert!(gate.wait_reached(1, TIMEOUT), "旧来源解码应进入闸门");

    // 来源切换：旧请求取消，新来源立即 Loading；旧解码完成/失败都不能落到新来源。
    assert!(runtime.set_source(handle, Some(fresh.clone())));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(gate.wait_reached(2, TIMEOUT), "新来源的解码应进入闸门");
    gate.release();
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    let bitmap = runtime.bitmap(handle).expect("应为新来源的位图");
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert_eq!(
        runtime.metadata(handle).expect("元数据").format(),
        Some(gelv_ui::image::ImageFormat::Png)
    );
    assert_eq!(
        runtime.take_event(handle),
        Some(ImageEvent::Load),
        "只交付新来源的一次 on_load"
    );
    assert_eq!(
        runtime.take_event(handle),
        None,
        "旧来源的 on_error 不得到达"
    );
    assert_eq!(runtime.poll().completed_jobs(), 0);

    // 旧来源的陈旧失败没有被记录：重新挂载它会真正再解码一次。
    let reached_before = gate.reached();
    let old_again = runtime.mount(old, options());
    assert_eq!(
        runtime.state(old_again),
        Some(ImageState::Loading),
        "陈旧失败不得写入失败记录"
    );
    assert!(wait_settled(&mut runtime, &[old_again], TIMEOUT));
    assert_eq!(runtime.state(old_again), Some(ImageState::Error));
    assert!(gate.reached() > reached_before);
}

#[test]
fn hidden_and_unmounted_images_cancel_without_delivering_callbacks() {
    let gate = ImageDecodeGate::new();
    let config = ImageRuntimeConfig::new().with_max_concurrent_decodes(1);
    let mut runtime = ImageRuntime::with_test_gate(config, gate.clone()).expect("运行时");
    let first = png_source("visible", 4, 4, [1, 9, 1, 255]);
    let second = png_source("unmounted", 4, 4, [9, 1, 9, 255]);

    // 工作线程被闸门挡住时，UI 线程调用立即返回，不阻塞。
    let started = Instant::now();
    let handle = runtime.mount(first.clone(), options());
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(gate.wait_reached(1, TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert_eq!(runtime.poll().completed_jobs(), 0);
    assert_eq!(runtime.take_event(handle), None);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "UI 线程操作不得等待被阻塞的后台解码"
    );

    // 变为隐藏：取消请求、释放像素/固定/事件；放行后的完成不应用也不缓存。
    assert!(runtime.set_visible(handle, false));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(runtime.bitmap(handle).is_none());
    assert_eq!(runtime.take_event(handle), None);
    gate.release();
    assert!(gate.wait_idle(TIMEOUT), "放行后等待工作线程离开闸门");
    gate.close();
    assert_eq!(
        runtime
            .poll_wait(Duration::from_millis(100))
            .completed_jobs(),
        0,
        "隐藏取消后的完成不得应用"
    );
    assert_eq!(runtime.cache_entry_count(), 0);
    assert_eq!(runtime.take_event(handle), None);

    // 再次可见：重新发起请求（闸门仍关闭），放行后正常 loaded 并交付一次 on_load。
    assert!(runtime.set_visible(handle, true));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(gate.wait_reached(2, TIMEOUT));
    gate.release();
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);

    // 加载中卸载：取消请求，放行后没有回调，也不进入缓存。
    gate.close();
    let pending = runtime.mount(second, options());
    assert_eq!(runtime.state(pending), Some(ImageState::Loading));
    assert!(gate.wait_reached(3, TIMEOUT));
    assert!(runtime.unmount(pending));
    gate.release();
    assert_eq!(
        runtime
            .poll_wait(Duration::from_millis(100))
            .completed_jobs(),
        0
    );
    assert_eq!(runtime.state(pending), None);
    assert!(runtime.bitmap(pending).is_none());
    assert_eq!(runtime.take_event(pending), None);
    assert_eq!(
        runtime.cache_entry_count(),
        1,
        "只有仍显示的第一个 Image 在缓存里"
    );
    assert!(runtime.unmount(handle));
}

#[test]
fn runtimes_do_not_share_cache_or_failure_records() {
    let good = png_source("window-private", 4, 4, [5, 5, 5, 255]);
    let bad = corrupt_source("window-private-bad");
    let mut first = ImageRuntime::new().expect("运行时 1");
    let mut second = ImageRuntime::new().expect("运行时 2");
    let handle = mount_and_load(&mut first, good.clone(), options());
    assert!(first.is_cached(&good, options()));
    assert!(first.unmount(handle));

    // 第二个运行时（另一个窗口）没有共享缓存：必须先 Loading。
    let other = second.mount(good.clone(), options());
    assert_eq!(
        second.state(other),
        Some(ImageState::Loading),
        "缓存不跨窗口共享"
    );
    assert!(wait_settled(&mut second, &[other], TIMEOUT));
    assert_eq!(second.state(other), Some(ImageState::Loaded));
    assert!(second.unmount(other));

    // 失败记录同样按窗口独立。
    let failed = first.mount(bad.clone(), options());
    assert!(wait_settled(&mut first, &[failed], TIMEOUT));
    assert_eq!(first.state(failed), Some(ImageState::Error));
    assert!(first.unmount(failed));
    let repeat = first.mount(bad.clone(), options());
    assert_eq!(first.state(repeat), Some(ImageState::Error));
    let fresh = second.mount(bad, options());
    assert_eq!(
        second.state(fresh),
        Some(ImageState::Loading),
        "失败记录不跨窗口共享"
    );
    assert!(wait_settled(&mut second, &[fresh], TIMEOUT));
    assert_eq!(second.state(fresh), Some(ImageState::Error));
}

#[test]
fn clear_api_empties_cache_and_failure_records_but_keeps_displayed_pins() {
    let good = png_source("clear-good", 4, 4, [8, 8, 8, 255]);
    let bad = corrupt_source("clear-bad");
    let mut runtime = ImageRuntime::new().expect("运行时");
    let handle = mount_and_load(&mut runtime, good.clone(), options());
    assert_eq!(runtime.clear_cache(), 0, "显示中的条目被固定，不清空");
    assert!(runtime.is_cached(&good, options()));
    assert!(runtime.unmount(handle));
    assert_eq!(runtime.cache_entry_count(), 1);
    assert_eq!(runtime.clear_cache(), 1, "卸载后未固定的条目可被清空");
    assert_eq!(runtime.cache_entry_count(), 0);
    assert!(!runtime.is_cached(&good, options()));

    // 失败记录：清空后同一坏来源会重新尝试；clear() 同时清缓存与失败记录。
    let failed = runtime.mount(bad.clone(), options());
    assert!(wait_settled(&mut runtime, &[failed], TIMEOUT));
    assert_eq!(runtime.state(failed), Some(ImageState::Error));
    assert!(runtime.unmount(failed));
    assert_eq!(runtime.clear(), 0, "失败请求不产生缓存条目");
    let retried = runtime.mount(bad, options());
    assert_eq!(runtime.state(retried), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[retried], TIMEOUT));
    assert_eq!(runtime.state(retried), Some(ImageState::Error));
    assert!(runtime.unmount(retried));
}

#[test]
fn events_are_once_per_request_and_source_or_option_changes_start_new_requests() {
    let a = png_source("switch-a", 2, 2, [1, 2, 3, 255]);
    let b = png_source("switch-b", 4, 4, [4, 5, 6, 255]);
    let bad = corrupt_source("switch-bad");
    let mut runtime = ImageRuntime::new().expect("运行时");
    let handle = mount_and_load(&mut runtime, a.clone(), options());
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);
    assert_eq!(runtime.poll().completed_jobs(), 0);
    assert_eq!(runtime.take_event(handle), None);

    // 同一来源与同一选项是空操作：不重启、不重复 on_load。
    assert!(runtime.set_source(handle, Some(a.clone())));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(handle), None);
    assert!(runtime.set_request_options(handle, options()));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(handle), None);

    // 来源切换：立即 Loading，完成后是新来源的像素与一次新 on_load。
    assert!(runtime.set_source(handle, Some(b.clone())));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(
        runtime.metadata(handle).expect("元数据").pixel_size(),
        PixelSize::new(4, 4)
    );
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);

    // 请求选项变化（最大目标像素）产生新的请求键与新一次事件。
    let small = options().with_max_pixels(2, 2).expect("合法目标像素");
    assert!(runtime.set_request_options(handle, small));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(
        runtime.metadata(handle).expect("元数据").pixel_size(),
        PixelSize::new(2, 2)
    );
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);

    // 切到坏来源：一次 on_error，之后不重复；切空为 Empty 且无事件。
    assert!(runtime.set_source(handle, Some(bad)));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Error));
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Error));
    assert_eq!(runtime.take_event(handle), None);
    assert_eq!(runtime.take_event(handle), None);
    assert!(runtime.set_source(handle, None));
    assert_eq!(runtime.state(handle), Some(ImageState::Empty));
    assert!(runtime.bitmap(handle).is_none());
    assert_eq!(runtime.metadata(handle), None);
    assert_eq!(runtime.take_event(handle), None);

    // 切回仍缓存在内存里的 A：先恢复默认选项（与首次加载 A 的请求键一致），
    // 再从缓存直接 loaded 并交付新请求的一次 on_load。
    assert!(runtime.set_request_options(handle, options()));
    assert_eq!(runtime.state(handle), Some(ImageState::Empty));
    assert!(runtime.set_source(handle, Some(a.clone())));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);
    assert!(runtime.unmount(handle));
    assert_eq!(runtime.state(handle), None);
    assert!(runtime.bitmap(handle).is_none());
    assert!(!runtime.set_source(handle, Some(a)));
}

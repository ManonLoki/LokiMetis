//! NSH 自带静态图、GIF 和 WebP 渲染。APNG 使用已有的透明画布合成器。

use loki_metris_core::ImageFormat;
use nsh_core::{ResizeMode, element::ImageSrc, prelude::*};
use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::Semaphore;

mod png_animation;

const MAX_DIMENSION: u32 = 8192;
const MAX_FRAMES: usize = 2048;
const WORK_BYTES: u64 = 64 * 1024 * 1024;
const RETAINED_BYTES: u64 = 128 * 1024 * 1024;
const TOTAL_BYTES: u64 = 512 * 1024 * 1024;
static IN_USE: AtomicU64 = AtomicU64::new(0);

/// 只在可见组件持有像素，UI 关闭或切换图片即归还配额。
struct Budget(u64);

impl Budget {
    /// 以原子计数限制全部在途预览可持有的像素。
    fn acquire(bytes: u64) -> Option<Self> {
        IN_USE
            .try_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                used.checked_add(bytes)
                    .filter(|&total| total <= TOTAL_BYTES)
            })
            .ok()
            .map(|_| Self(bytes))
    }
}

impl Drop for Budget {
    /// 图片视图或任务结束时归还像素额度。
    fn drop(&mut self) {
        IN_USE.fetch_sub(self.0, Ordering::Release);
    }
}

/// 为 NSH 提供 RGBA 帧，暂停时保留首帧、临时预览通过父组件卸载释放解码状态。
pub(crate) fn gallery_image(
    format: ImageFormat,
    bytes: Arc<[u8]>,
    label: String,
    play: bool,
) -> View {
    if format != ImageFormat::Png || !is_animated_png(&bytes) {
        return view().w_full().h_full().child(
            image(super::encoded_image(format.mime_type(), &bytes))
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Contain)
                .label(label),
        );
    }
    let frame = signal(ImageSrc::from(""));
    let code = signal(false);
    spawn(async move {
        static DECODERS: OnceLock<Arc<Semaphore>> = OnceLock::new();
        let Ok(permit) = DECODERS
            .get_or_init(|| Arc::new(Semaphore::new(2)))
            .clone()
            .acquire_owned()
            .await
        else {
            return;
        };
        let Ok(Ok((decoded, plays))) = blocking(move || {
            let _permit = permit;
            png_animation::decode(&bytes)
        })
        .await
        else {
            code.set(true);
            return;
        };
        let usage = decoded
            .iter()
            .map(|frame| frame.buffer().as_raw().len() as u64)
            .sum();
        let Some(_budget) = Budget::acquire(usage) else {
            code.set(true);
            return;
        };
        let frames = decoded
            .into_iter()
            .map(|value| {
                let wait = Duration::from(value.delay()).max(Duration::from_millis(16));
                let (width, height) = value.buffer().dimensions();
                (
                    ImageSrc::rgba(width, height, value.into_buffer().into_raw()),
                    wait,
                )
            })
            .collect::<Vec<_>>();
        if frames.is_empty() {
            return;
        }
        let mut round = 0_u32;
        loop {
            for (source, wait) in &frames {
                frame.set(source.clone());
                if !play || frames.len() == 1 {
                    std::future::pending::<()>().await;
                }
                timer(*wait).await;
            }
            round = round.saturating_add(1);
            if plays.is_some_and(|plays| round >= plays) {
                std::future::pending::<()>().await;
            }
        }
    });
    let error = label.clone();
    view()
        .w_full()
        .h_full()
        .child(
            image(frame)
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Contain)
                .label(label),
        )
        .child(when(code, move || super::caption(error.clone())))
}

/// acTL 必须位于首个 IDAT 之前。分块长度以已验证的切片推进，避免扫描像素或误认载荷字符串。
fn is_animated_png(bytes: &[u8]) -> bool {
    let Some(mut rest) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return false;
    };
    while let Some((header, body)) = rest.split_first_chunk::<8>() {
        match &header[4..] {
            b"acTL" => return true,
            b"IDAT" | b"IEND" => return false,
            _ => {}
        }
        let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let Some(next) = len.checked_add(4).and_then(|end| body.get(end..)) else {
            return false;
        };
        rest = next;
    }
    false
}

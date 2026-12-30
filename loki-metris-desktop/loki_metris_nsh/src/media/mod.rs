//! NSH 自带静态图、GIF 和 WebP 渲染。APNG 使用已有的透明画布合成器。

use loki_metris_core::ImageFormat;
use nsh_core::{ResizeMode, element::ImageSrc, image::animation, prelude::*};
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

/// 图片内容来自内嵌资源或服务验证过的文件，MIME 类型由调用点固定。
pub(crate) fn encoded_image(kind: &'static str, bytes: &[u8]) -> ImageSrc {
    ImageSrc::from(nsh_core::platform::clipboard::data_uri(kind, bytes))
}

/// 为 NSH 提供 RGBA 帧，暂停时保留首帧、临时预览通过父组件卸载释放解码状态。
pub(crate) fn gallery_image(
    format: ImageFormat,
    bytes: Arc<[u8]>,
    label: String,
    play: bool,
) -> View {
    let play = play && !nsh_core::element::reduce_motion();
    let apng = format == ImageFormat::Png && is_animated_png(&bytes);
    let poster = !play && animation::format(&bytes).is_some();
    if !apng && !poster {
        return view().w_full().h_full().child(
            image(encoded_image(format.mime_type(), &bytes))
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
        if poster {
            let result = blocking(move || {
                let _permit = permit;
                still_frame(&bytes, format)
            })
            .await;
            match result {
                Ok(Ok(first)) => frame.set(first),
                _ => code.set(true),
            }
            return;
        }
        let Ok(Ok((decoded, plays))) = blocking(move || {
            let _permit = permit;
            png_animation::decode(&bytes, play)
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
        .child(when(code, move || crate::ui::caption(error.clone())))
}

/// NSH 的普通图片会自动播放。静止预览仅提交首帧，静态 WebP 保留原图。
fn still_frame(bytes: &[u8], format: ImageFormat) -> Result<ImageSrc, String> {
    let kind = animation::format(bytes).ok_or("unknown animation")?;
    let decoded = animation::decode(bytes, kind, 0, true, |frame| {
        ImageSrc::rgba(frame.width(), frame.height(), frame.into_raw())
    })?;
    Ok(match decoded {
        Some(image) => image.first,
        None => encoded_image(format.mime_type(), bytes),
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 相同 GIF 再取首帧会获得独立像素，而非可自动播放的同一个内联地址。
    #[test]
    fn gif_preview_is_a_still_native_frame() {
        let bytes = include_bytes!("../../../tests/fixtures/monitor-loop.gif");
        let frame = still_frame(bytes, ImageFormat::Gif).unwrap();
        assert!(!frame.is_empty());
        assert_ne!(frame, encoded_image("image/gif", bytes));
        assert!(still_frame(b"GIF89a", ImageFormat::Gif).is_err());
    }

    /// 静态 WebP 继续复用 NSH 原生图像缓存。
    #[test]
    fn static_webp_keeps_the_encoded_source() {
        let mut bytes = Vec::new();
        ::image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
            .encode(&[4, 5, 6, 255], 1, 1, ::image::ExtendedColorType::Rgba8)
            .unwrap();
        assert_eq!(
            still_frame(&bytes, ImageFormat::Webp).unwrap(),
            encoded_image("image/webp", &bytes)
        );
    }
}

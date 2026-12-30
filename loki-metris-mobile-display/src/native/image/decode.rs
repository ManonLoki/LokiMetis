//! GIF 交给 NSH 解码、合成和按需流式读取。各视图只共享不可变帧。

use super::{limits, source};
use nsh_core::{element::ImageSrc, image::animation};
use std::sync::{Arc, Mutex, Weak};

/// 像素由 NSH 直接使用，不经过 PNG 或跨语言的逐帧传输。
#[derive(Clone)]
pub(super) struct Frame {
    pub src: ImageSrc,
    pixels: Arc<[u8]>,
}

/// 静态图片复用原生图片加载器，GIF 保留 NSH 的播放数据。
pub(super) enum Picture {
    Static(ImageSrc),
    Gif(Gif),
}

pub(super) struct Gif {
    pub image: animation::Decoded<Frame>,
    pub plays: u32,
    // 只保留非流式动图的来源用于活跃视图间的精确内容匹配。
    input: Vec<u8>,
}

impl Gif {
    fn decode(bytes: Vec<u8>) -> Result<Self, String> {
        let header = limits::inspect(&bytes)?;
        let format = animation::format(&bytes).ok_or("GIF 格式无效")?;
        let image = animation::decode(&bytes, format, 0, true, |frame| {
            let (width, height) = frame.dimensions();
            let pixels: Arc<[u8]> = frame.into_raw().into();
            Frame {
                src: ImageSrc::rgba(width, height, pixels.clone()),
                pixels,
            }
        })?
        .ok_or("GIF 没有可用帧")?;
        let frames = image.animation.as_ref();
        if image.natural != header.size
            || frames.map_or(1, animation::Animation::len) != header.frames
        {
            return Err("GIF 未能完整解码".into());
        }
        if header.first_opaque
            && image
                .first
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] != 255)
        {
            return Err("GIF 不透明首帧包含无效颜色".into());
        }
        // 流式解码器持有自己的播放位置，不能在两个可独立暂停的视图之间复用。
        let input = if frames.is_some_and(animation::Animation::streams) {
            Vec::new()
        } else {
            bytes
        };
        Ok(Self {
            image,
            plays: header.plays,
            input,
        })
    }

    fn retained(&self) -> usize {
        let frames = self.image.animation.as_ref();
        self.input.len()
            + frames.map_or(0, animation::Animation::other_bytes)
            + self.image.first.pixels.len() * frames.map_or(1, animation::Animation::held_frames)
    }
}

/// NSH 的后台池执行文件读取和解码。只保留在用视图的弱引用，最后一个视图关闭就释放。
pub(super) fn prepare(source: String, pending: Weak<()>) -> Result<Arc<Picture>, String> {
    static LIVE: Mutex<Vec<Weak<Picture>>> = Mutex::new(Vec::new());
    const MAX_LIVE: usize = 192 << 20;
    let mut live = LIVE.lock().unwrap_or_else(|lock| lock.into_inner());
    if pending.strong_count() == 0 {
        return Err("图片请求已取消".into());
    }
    let Some(bytes) = source::load(&source)? else {
        return Ok(Arc::new(Picture::Static(ImageSrc::from(source))));
    };
    live.retain(|entry| entry.strong_count() != 0);
    let mut used = 0;
    for picture in live.iter().filter_map(Weak::upgrade) {
        if let Picture::Gif(gif) = picture.as_ref() {
            if gif.input == bytes {
                return Ok(picture);
            }
            used += gif.retained();
        }
    }
    let decoded = Gif::decode(bytes)?;
    if used + decoded.retained() > MAX_LIVE {
        return Err("动图同时显示的像素超过限额".into());
    }
    let picture = Arc::new(Picture::Gif(decoded));
    live.push(Arc::downgrade(&picture));
    Ok(picture)
}

#[cfg(test)]
#[path = "decode_test.rs"]
mod tests;

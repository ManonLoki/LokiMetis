//! Hook 图片使用 NSH 的资源任务、图片视图和动画解码器。

mod decode;
#[cfg(test)]
mod fixtures;
mod limits;
mod playback;
mod source;
#[cfg(test)]
#[path = "image_test.rs"]
mod tests;

use decode::Picture;
use nsh_core::{ResizeMode, element::ImageSrc, prelude::*};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const MAX_SOURCE: usize = 32 << 20;
static QUEUED_BYTES: AtomicUsize = AtomicUsize::new(0);
static QUEUED_COUNT: AtomicUsize = AtomicUsize::new(0);

/// 对进入 NSH 后台池的图片任务限制总来源长度和数量。
struct Admission(usize);

impl Admission {
    fn reserve(size: usize) -> Result<Self, String> {
        if QUEUED_COUNT
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < 33).then_some(n + 1)
            })
            .is_err()
        {
            return Err("图片解码队列已满".into());
        }
        if QUEUED_BYTES
            .try_update(Ordering::AcqRel, Ordering::Acquire, |bytes| {
                bytes.checked_add(size).filter(|&total| total <= 48 << 20)
            })
            .is_err()
        {
            QUEUED_COUNT.fetch_sub(1, Ordering::Release);
            return Err("图片解码队列超过字节限额".into());
        }
        Ok(Self(size))
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        QUEUED_BYTES.fetch_sub(self.0, Ordering::Release);
        QUEUED_COUNT.fetch_sub(1, Ordering::Release);
    }
}

/// 只读本地缓存或内联数据，常用静态图直接交给 NSH。
async fn load(uri: SharedString) -> Result<Arc<Picture>, String> {
    let permit = Admission::reserve(uri.len())?;
    if source::native(&uri)? {
        return Ok(Arc::new(Picture::Static(ImageSrc::from(uri))));
    }
    let owner = Arc::new(());
    let pending = Arc::downgrade(&owner);
    let result = blocking(move || {
        let _permit = permit;
        decode::prepare(uri.to_string(), pending)
    })
    .await
    .map_err(|_| "图片任务中断")?;
    drop(owner);
    result
}

/// 单个可见位置独立控制动效许可。
#[derive(Clone, Debug, PartialEq, Props)]
pub struct LocalImageProps {
    /// 本地图片地址或内联图片。
    pub source: Prop<SharedString>,
    /// 当前页可见、应用在前台且未启用减少动态效果。
    pub active: Prop<bool>,
}

/// 每次图片来源切换只报告一次首次加载结果。
#[derive(Clone, Debug, PartialEq, Event)]
pub enum LocalImageEvent {
    /// 图片的原始像素尺寸。
    #[args(width, height)]
    Ready(i32, i32),
    /// 读取、校验、解码或显示失败。
    #[args(message)]
    Failed(String),
}

/// NSH 在来源变化或视图卸载时丢弃上一轮资源、播放及错误回调。
#[component]
pub fn LocalImage(props: LocalImageProps, cx: Scope<LocalImageEvent>) -> impl IntoElement {
    let picture = resource(move || Some(props.source.get()), |uri, _| load(uri));
    effect(move || {
        if !picture.loading()
            && let Some(error) = picture.error()
        {
            cx.emit(LocalImageEvent::Failed(error));
        }
    });
    view().w_full().h_full().child(dynamic(move || {
        if picture.loading() || picture.error().is_some() {
            return None;
        }
        let picture = picture.get()?;
        let natural = match picture.as_ref() {
            Picture::Gif(gif) => Some(gif.image.natural),
            Picture::Static(_) => None,
        };
        let settled = stored(false);
        Some(
            image(playback::source(picture, props.active))
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Contain)
                .fade_duration(0.0)
                .on_load(move |size: &Size<DevicePixels>| {
                    if !settled.replace(true) {
                        let (width, height) = natural
                            .map(|(w, h)| (w as i32, h as i32))
                            .unwrap_or((size.width.0, size.height.0));
                        cx.emit(LocalImageEvent::Ready(width, height));
                    }
                })
                .on_error(move |message: &str| {
                    if !settled.replace(true) {
                        cx.emit(LocalImageEvent::Failed(message.to_owned()));
                    }
                }),
        )
    }))
}

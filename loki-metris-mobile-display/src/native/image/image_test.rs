//! 检查 NSH 图像组件的来源限制、首帧像素、共用帧与流式内存。

use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::fs;

fn inline(bytes: &[u8]) -> String {
    format!("data:image/gif;base64,{}", STANDARD.encode(bytes))
}

fn prepare(source: &str) -> Result<Arc<Picture>, String> {
    let owner = Arc::new(());
    decode::prepare(source.to_owned(), Arc::downgrade(&owner))
}

#[test]
fn live_views_share_only_immutable_frames() {
    let source = inline(include_bytes!("../../tests/fixtures/assets/two-frame.gif"));
    let first = prepare(&source).unwrap();
    let second = prepare(&source).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    let Picture::Gif(gif) = first.as_ref() else {
        panic!()
    };
    assert_eq!(gif.image.natural, (64, 64));
    assert_eq!(gif.plays, 0);
    let frames = gif.image.animation.as_ref().unwrap();
    assert_eq!(frames.delays, [1000, 1000]);
    assert_ne!(frames.frame(0).src, frames.frame(1).src);
    let released = Arc::downgrade(&second);
    drop(first);
    drop(second);
    assert!(released.upgrade().is_none());
}

#[test]
fn static_and_large_pngs_use_the_stock_decoder_without_rewrites() {
    let path = std::env::temp_dir().join(format!("loki-static-{}.png", uuid::Uuid::new_v4()));
    let bytes = include_bytes!("../../tests/fixtures/assets/hook.png");
    fs::write(&path, bytes).unwrap();
    let uri = fixtures::file_url(&path);
    let first = prepare(&uri).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(9 * 1024 * 1024)
        .unwrap();
    let large = prepare(&uri).unwrap();
    fs::remove_file(path).unwrap();
    for result in [first, large] {
        assert!(
            matches!(result.as_ref(), Picture::Static(src) if *src == ImageSrc::from(uri.clone()))
        );
    }
}

#[test]
fn invalid_or_cancelled_sources_never_reach_the_native_player() {
    for bad in [b"GIF89a".as_slice(), b"GIF90a-invalid", b"not a GIF"] {
        assert!(prepare(&inline(bad)).is_err());
    }
    assert!(decode::prepare("file:///unread".to_owned(), std::sync::Weak::new()).is_err());
    assert!(prepare("https://example.invalid/remote.gif").is_err());
}

#[test]
fn queued_inputs_have_a_shared_limit_and_release_on_drop() {
    let reservations = (0..33)
        .map(|_| Admission::reserve(1).unwrap())
        .collect::<Vec<_>>();
    assert!(Admission::reserve(1).is_err());
    drop(reservations);
    let permit = Admission::reserve(48 << 20).unwrap();
    assert!(Admission::reserve(1).is_err());
    drop(permit);
    assert!(Admission::reserve(1).is_ok());
}

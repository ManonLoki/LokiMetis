use super::*;
use crate::native::image::fixtures::{frame, gif};

struct Sample {
    pixels: Vec<u8>,
    duration_ms: u32,
}

struct Sampled {
    width: u32,
    height: u32,
    plays: Option<u32>,
    frames: Vec<Sample>,
}

/// 从 NSH 实际缓存的帧取色，单帧没有播放计时。
fn decode(bytes: &[u8]) -> Result<Sampled, String> {
    let gif = Gif::decode(bytes.to_vec())?;
    let (width, height) = gif.image.natural;
    let frames = match gif.image.animation {
        Some(animation) => animation
            .cached()
            .iter()
            .zip(&animation.delays)
            .map(|(frame, &duration_ms)| Sample {
                pixels: frame.pixels.to_vec(),
                duration_ms,
            })
            .collect(),
        None => vec![Sample {
            pixels: gif.image.first.pixels.to_vec(),
            duration_ms: 0,
        }],
    };
    Ok(Sampled {
        width,
        height,
        frames,
        plays: (gif.plays > 0).then_some(gif.plays),
    })
}

// 红、蓝、绿三种 RGBA 颜色
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

#[test]
// 真实的 GIF87a 与最小的 GIF89a 夹具都能解码出完整画布
fn real_gif87a_and_minimal_gif89a_fixtures_decode_complete_canvases() {
    // 真实的双帧 GIF：64x64、两帧
    let animation = decode(include_bytes!("../../tests/fixtures/assets/two-frame.gif")).unwrap();
    assert_eq!(
        (animation.width, animation.height, animation.frames.len()),
        (64, 64, 2)
    );
    assert_eq!(animation.plays, None);
    assert_eq!(animation.frames[0].duration_ms, 1000);
    assert_ne!(animation.frames[0].pixels, animation.frames[1].pixels);
    // 最小的 1x1 GIF
    let single = decode(include_bytes!("../../tests/fixtures/assets/hook.gif")).unwrap();
    assert_eq!(
        (single.width, single.height, single.frames.len()),
        (1, 1, 1)
    );
    assert_eq!(single.frames[0].pixels, [0, 0, 0, 0]);
}

#[test]
// 透明色与“恢复到上一帧”“恢复背景”两种处置方式能正确合成矩形帧
fn transparency_and_restore_previous_and_background_compose_rectangular_frames() {
    // 第一帧：两个红色像素
    let first = frame([0, 0, 2, 1], &[1, 1]);
    // 第二帧：左侧涂蓝，处置方式 3（恢复到上一帧）
    let mut second = frame([0, 0, 1, 1], &[2]);
    second.disposal = 3;
    // 第三帧：右侧涂绿，处置方式 2（恢复背景）
    let mut third = frame([1, 0, 1, 1], &[3]);
    third.disposal = 2;
    third.transparent = Some(0);
    // 第四帧：透明像素，保留画布原色
    let mut fourth = frame([0, 0, 1, 1], &[0]);
    fourth.transparent = Some(0);
    let animation = decode(&gif(2, 1, None, vec![first, second, third, fourth])).unwrap();
    assert_eq!(animation.frames[0].pixels, [RED, RED].concat());
    assert_eq!(animation.frames[1].pixels, [BLUE, RED].concat());
    // 第三帧：第二帧已恢复，所以左边回到红色
    assert_eq!(animation.frames[2].pixels, [RED, GREEN].concat());
    // 第四帧：右侧已按背景（透明）清除
    assert_eq!(animation.frames[3].pixels, [RED, [0; 4]].concat());
    // 原帧没有透明色时也必须验证 NSH 的背景处置规则
    let mut erased = frame([1, 0, 1, 1], &[2]);
    erased.disposal = 2;
    let animation = decode(&gif(
        2,
        1,
        None,
        vec![
            frame([0, 0, 2, 1], &[1, 1]),
            erased,
            frame([0, 0, 1, 1], &[3]),
        ],
    ))
    .unwrap();
    // NSH 以透明色清除矩形，保留更新后的左侧像素
    assert_eq!(animation.frames[2].pixels, [GREEN, [0; 4]].concat());
}

#[test]
// 局部调色板与隔行四趟扫描按逻辑行排列
fn local_palette_and_four_interlace_passes_use_logical_rows() {
    // 局部调色板覆盖全局调色板
    let mut local = frame([0, 0, 1, 1], &[1]);
    local.palette = Some(vec![[0, 0, 0], [7, 8, 9]]);
    let animation = decode(&gif(1, 1, None, vec![local])).unwrap();
    assert_eq!(animation.frames[0].pixels, [7, 8, 9, 255]);
    // 隔行：8 行的数据按四趟顺序存放
    let mut interlaced = frame([0, 0, 1, 8], &[0, 0, 2, 2, 1, 3, 1, 3]);
    interlaced.interlaced = true;
    let animation = decode(&gif(1, 8, None, vec![interlaced])).unwrap();
    // 解码后各行回到逻辑顺序
    assert_eq!(
        animation.frames[0].pixels,
        [
            [0, 0, 0, 255],
            RED,
            BLUE,
            GREEN,
            [0, 0, 0, 255],
            RED,
            BLUE,
            GREEN
        ]
        .concat()
    );
}

#[test]
// Netscape 的重复次数转为总播放次数，过短的延迟被规范化
fn netscape_repeats_become_total_plays_and_short_delays_are_normalized() {
    // Netscape 重复次数换算成总播放次数：无扩展为 1，0 为无限，n 为 n+1
    for (repeat, plays) in [
        (None, Some(1)),
        (Some(0), None),
        (Some(1), Some(2)),
        (Some(u16::MAX), Some(65536)),
    ] {
        let animation = decode(&gif(1, 1, repeat, vec![frame([0, 0, 1, 1], &[1])])).unwrap();
        assert_eq!(animation.plays, plays, "repeat {repeat:?}");
    }
    // 过短的延迟（小于 2/100 秒）按 100 毫秒处理，其余乘 10
    for (delay, duration) in [(0, 100), (1, 100), (2, 20), (7, 70)] {
        let mut item = frame([0, 0, 1, 1], &[1]);
        item.delay = delay;
        assert_eq!(
            decode(&gif(1, 1, None, vec![item, frame([0, 0, 1, 1], &[0])]))
                .unwrap()
                .frames[0]
                .duration_ms,
            duration
        );
    }
}

#[test]
// 截断的块、保留的处置方式与非法矩形都会失败
fn truncated_blocks_reserved_disposal_and_invalid_rectangles_fail() {
    let bytes = gif(1, 1, None, vec![frame([0, 0, 1, 1], &[1])]);
    // 在每个位置截断都应报错
    for end in 0..bytes.len() {
        assert!(decode(&bytes[..end]).is_err(), "truncation at {end}");
    }
    // 空矩形与越界矩形都应失败
    for rect in [[0, 0, 0, 1], [1, 0, 1, 1], [65535, 0, 65535, 1]] {
        assert!(decode(&gif(1, 1, None, vec![frame(rect, &[1])])).is_err());
    }
    // 保留的处置方式 7
    let mut reserved = frame([0, 0, 1, 1], &[1]);
    reserved.disposal = 7;
    assert!(decode(&gif(1, 1, None, vec![reserved])).is_err());
    // 颜色索引超出调色板
    let mut missing_color = frame([0, 0, 1, 1], &[3]);
    missing_color.palette = Some(vec![[0; 3], [255; 3]]);
    assert!(decode(&gif(1, 1, None, vec![missing_color])).is_err());
}

#[test]
// 尺寸、帧数与总像素处理量都有硬上限
fn dimensions_frame_count_and_total_pixel_work_have_hard_limits() {
    // 尺寸为零、单边超限或像素总数超限都应失败
    for (width, height) in [(0, 1), (4097, 1), (2048, 8192)] {
        assert!(decode(&gif(width, height, None, vec![frame([0, 0, 1, 1], &[1])])).is_err());
    }
    // 513 帧超过 512 的上限
    let many = (0..513).map(|_| frame([0, 0, 1, 1], &[1])).collect();
    assert!(decode(&gif(1, 1, None, many)).is_err());
    // 预算在交给 NSH 之前检查，拒绝过大画布的第 129 帧。
    let large = (0..129).map(|_| frame([0, 0, 1, 1], &[1])).collect();
    assert!(limits::inspect(&gif(1024, 1024, None, large)).is_err());
    assert!(limits::inspect(&gif(4096, 4096, None, vec![frame([0, 0, 1, 1], &[1])])).is_ok());
}

#[test]
fn a_large_animation_streams_at_natural_size_and_reaches_the_final_frame() {
    use crate::native::image::fixtures;
    use std::time::{Duration, Instant};
    let frames = (0..120)
        .map(|index| fixtures::frame([0, 0, 1, 1], &[1 + index % 2]))
        .collect();
    let gif = Gif::decode(fixtures::gif(512, 512, Some(0), frames)).unwrap();
    assert_eq!(gif.image.natural, (512, 512));
    let frames = gif.image.animation.as_ref().unwrap();
    assert!(frames.streams());
    assert!(frames.held_frames() <= 4);
    assert_eq!(frames.len(), 120);
    assert_eq!(&frames.frame(0).pixels[..4], &[255, 0, 0, 255]);
    let start = Instant::now();
    loop {
        let last = frames.frame(119);
        if last.pixels[..4] == [0, 0, 255, 255] {
            assert_eq!(last.pixels.len(), 512 * 512 * 4);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
}

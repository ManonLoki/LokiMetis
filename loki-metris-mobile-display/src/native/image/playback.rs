//! NSH 管理解码和帧内存。每个位置独立记录前台播放时长，暂停期间不创建定时器。

use super::decode::{Frame, Picture};
use nsh_core::{element::ImageSrc, image::animation::Animation, prelude::*, time::now};
use std::{sync::Arc, time::Duration};

/// 用累计边界直接定位当前帧，事件循环延迟时跳过已经结束的帧。
struct Timeline {
    ends: Vec<u64>,
    plays: u32,
}

impl Timeline {
    fn new(delays: &[u32], plays: u32) -> Self {
        let mut total = 0;
        let ends = delays
            .iter()
            .map(|delay| {
                total += u64::from(*delay);
                total
            })
            .collect();
        Self { ends, plays }
    }

    /// 最终帧不再调度下一次播放。
    fn at(&self, elapsed: Duration) -> (usize, Option<Duration>) {
        let Some(&duration) = self.ends.last() else {
            return (0, None);
        };
        let ms = elapsed.as_millis() as u64;
        if self.ends.len() == 1
            || duration == 0
            || self.plays != 0 && ms / duration >= u64::from(self.plays)
        {
            return (self.ends.len() - 1, None);
        }
        let phase = ms % duration;
        let index = self.ends.partition_point(|end| *end <= phase);
        (index, Some(Duration::from_millis(self.ends[index] - phase)))
    }
}

/// NSH 在大图流式解码尚未完成时返回上一帧，按显示节奏重新取当下的帧。
async fn play(
    frames: &Animation<Frame>,
    timeline: &Timeline,
    elapsed: Duration,
    source: Signal<ImageSrc>,
) {
    let started = now();
    let mut final_wait = None;
    loop {
        let time = now();
        let (index, next) = timeline.at(elapsed + time.saturating_duration_since(started));
        source.set(frames.frame(index).src);
        let delay = match next {
            Some(delay) if frames.streams() => delay.min(Duration::from_millis(32)),
            Some(delay) => delay,
            None if frames.streams() => {
                let end = final_wait.get_or_insert(time + Duration::from_secs(1));
                if time >= *end {
                    return;
                }
                Duration::from_millis(32)
            }
            None => return,
        };
        timer(delay).await;
    }
}

/// 关闭动效、切到后台和卸载都由 NSH 所有者取消播放任务。
pub(super) fn source(picture: Arc<Picture>, active: Prop<bool>) -> Signal<ImageSrc> {
    let first = match picture.as_ref() {
        Picture::Static(src) => return signal(src.clone()),
        Picture::Gif(gif) => gif.image.first.src.clone(),
    };
    let source = signal(first);
    let Picture::Gif(gif) = picture.as_ref() else {
        return source;
    };
    let Some(animation) = &gif.image.animation else {
        return source;
    };
    let timeline = Arc::new(Timeline::new(&animation.delays, gif.plays));
    let elapsed = stored(Duration::ZERO);
    effect(move || {
        if !active.get() {
            return;
        }
        let started = now();
        let progress = elapsed.with(|time| *time);
        cleanup(move || {
            elapsed.replace(progress + now().saturating_duration_since(started));
        });
        let picture = picture.clone();
        let timeline = timeline.clone();
        spawn(async move {
            if let Picture::Gif(gif) = picture.as_ref()
                && let Some(frames) = gif.image.animation.as_ref()
            {
                play(frames, &timeline, progress, source).await;
            }
        });
    });
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两次恢复都从暂停时的剩余帧时间继续，长时间挂起不推进时钟。
    #[test]
    fn pause_preserves_remaining_time_and_independent_playheads() {
        let times = Timeline::new(&[50, 200], 0);
        let ms = Duration::from_millis;
        assert_eq!(times.at(ms(30)), (0, Some(ms(20))));
        assert_eq!(times.at(ms(49)), (0, Some(ms(1))));
        assert_eq!(times.at(ms(50)), (1, Some(ms(200))));
        assert_eq!(times.at(ms(130)), (1, Some(ms(120))));
        assert_eq!(times.at(ms(1_000_249)), (1, Some(ms(1))));
        assert_eq!(times.at(ms(250)), (0, Some(ms(50))));
        assert_eq!(times.at(ms(0)), (0, Some(ms(50))));
    }

    /// 有限次结束、事件循环超时追赶和单帧都不再安排唤醒。
    #[test]
    fn final_frame_stops_and_late_ticks_do_not_extend_the_movie() {
        let times = Timeline::new(&[50, 200], 2);
        assert_eq!(times.at(Duration::from_millis(250)).0, 0);
        assert_eq!(times.at(Duration::from_millis(500)), (1, None));
        assert_eq!(times.at(Duration::from_secs(600)), (1, None));
        assert_eq!(Timeline::new(&[20], 0).at(Duration::ZERO), (0, None));
    }
}

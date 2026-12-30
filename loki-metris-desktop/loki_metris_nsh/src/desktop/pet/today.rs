//! 今日摘要只格式化 core 资格投影，不在视图推导可用性或查询来源。

use loki_metris_core::{Completeness, Confidence, TodayUsageDisplay};

/// 窄窗保留短值与质量标记；可访问名称和悬停始终提供精确整数及完整质量。
pub(super) fn labels(display: TodayUsageDisplay, locale: &str, narrow: bool) -> (String, String) {
    let dictionary = crate::locale::dictionary();
    let t = |key: &str| dictionary.translate(locale, key, &[]);
    let (value, exact, quality) = match display {
        TodayUsageDisplay::Value {
            total_tokens,
            completeness,
            confidence,
        } => {
            let mut quality = Vec::new();
            match completeness {
                Completeness::Complete => {}
                Completeness::Partial => quality.push(t("monitor.pet.todayPartial")),
                Completeness::Unknown => quality.push(t("monitor.pet.todayUnknownQuality")),
            }
            match confidence {
                Confidence::Exact => {}
                Confidence::Derived => quality.push(t("monitor.pet.todayDerived")),
                Confidence::Suspected => quality.push(t("monitor.pet.todaySuspected")),
            }
            (
                crate::format_tokens::compact(total_tokens),
                crate::format_tokens::exact(total_tokens),
                quality.join(" · "),
            )
        }
        other => {
            let key = match other {
                TodayUsageDisplay::Pending => "monitor.pet.todayPending",
                TodayUsageDisplay::NoRecords => "monitor.pet.todayNoRecords",
                TodayUsageDisplay::Unavailable => "monitor.pet.todayUnavailable",
                TodayUsageDisplay::Expired => "monitor.pet.todayExpired",
                TodayUsageDisplay::Value { .. } => unreachable!(),
            };
            let text = t(key);
            (text.clone(), text, String::new())
        }
    };
    let quality = if quality.is_empty() {
        String::new()
    } else {
        format!(" · {quality}")
    };
    let full = dictionary.translate(locale, "monitor.pet.todayAria", &[("value", exact), ("quality", quality.clone())]);
    let visible = if narrow {
        format!("{value}{}", if quality.is_empty() { "" } else { "*" })
    } else {
        dictionary.translate(locale, "monitor.pet.todayVisible", &[("value", value), ("quality", quality)])
    };
    (visible, full)
}

/// 窄窗缩写保留完整辅助名称，部分质量与推算结果均可识别。
#[test]
fn keeps_exact_large_integer_and_quality_in_accessible_label() {
    let value = TodayUsageDisplay::Value {
        total_tokens: u64::MAX,
        completeness: Completeness::Partial,
        confidence: Confidence::Derived,
    };
    let (short, full) = labels(value, "en-US", true);
    assert!(short.ends_with('*'));
    assert!(full.contains("18,446,744,073,709,551,615"));
    assert!(full.contains("Partial") && full.contains("Derived"));
}

//! 扫描间隔和历史保留按字段保存，成功回执才替换当前值。

use crate::controls::{self, Action};
use super::{Receipt, Session, receive};
use crate::ui::{self, Card};
use loki_metris_core::{
    MAX_RETENTION_DAYS, MAX_SCAN_INTERVAL_MINUTES, MIN_RETENTION_DAYS, MIN_SCAN_INTERVAL_MINUTES,
    UsageSettingField, UsageSettings,
};
use nsh_core::prelude::*;

/// 从服务读取真实设置，草稿独立保留输入及提交状态。
pub(super) fn view(session: Session) -> View {
    let ready = signal(false);
    let failed = signal(false);
    let baseline = signal(UsageSettings::default());
    let locale = session.locale;
    let service = session.usage();
    let load = {
        let service = service.clone();
        move || {
            let Some(service) = service.clone() else {
                return;
            };
            failed.set(false);
            spawn(async move {
                match receive(service.usage_settings()).await {
                    Ok(settings) => batch(|| {
                        baseline.set(settings);
                        ready.set(true);
                    }),
                    Err(_) => failed.set(true),
                }
            });
        }
    };
    load();
    nsh_core::element::view()
        .gap_4()
        .child(when(failed, move || {
            let load = load.clone();
            ui::card(Card::Panel)
                .child(ui::error(locale.label("dashboard.error")))
                .child(
                    controls::action(locale.label("dashboard.retry"), Action::Standard, load)
                        .self_start(),
                )
        }))
        .child(when(ready, move || {
            let minute_service = service.clone();
            let day_service = service.clone();
            nsh_core::element::view()
                .gap_4()
                .child(field(
                    locale,
                    "privacy.scanInterval",
                    baseline,
                    UsageSettingField::ScanInterval,
                    move |value| {
                        minute_service
                            .as_ref()
                            .ok_or("usage_service_closed")?
                            .save_usage_setting(UsageSettingField::ScanInterval, value)
                    },
                ))
                .child(field(
                    locale,
                    "privacy.retentionDays",
                    baseline,
                    UsageSettingField::RetentionDays,
                    move |value| {
                        day_service
                            .as_ref()
                            .ok_or("usage_service_closed")?
                            .save_usage_setting(UsageSettingField::RetentionDays, value)
                    },
                ))
        }))
}

/// 同一个表单接受回车和显式保存，所有值域判断复用 core。
fn field(
    locale: crate::locale::Locale,
    prefix: &'static str,
    baseline: Signal<UsageSettings>,
    field: UsageSettingField,
    save: impl Fn(u16) -> Receipt<UsageSettings> + Clone + 'static,
) -> View {
    let busy = signal(false);
    let feedback = signal(None::<bool>);
    let initial = baseline.get_untracked();
    let (start, min, max) = match field {
        UsageSettingField::ScanInterval => (
            initial.scan_interval.get(),
            MIN_SCAN_INTERVAL_MINUTES,
            MAX_SCAN_INTERVAL_MINUTES,
        ),
        UsageSettingField::RetentionDays => (
            initial.retention_days.get(),
            MIN_RETENTION_DAYS,
            MAX_RETENTION_DAYS,
        ),
    };
    let draft = signal(Some(f64::from(start)));
    let valid = move || valid_change(baseline.get(), field, draft.get());
    let do_save = move || {
        if busy.get_untracked() {
            return;
        }
        let Some(value) = untracked(valid) else {
            return;
        };
        busy.set(true);
        let receipt = save(value);
        spawn(async move {
            match receive(receipt).await {
                Ok(saved) => {
                    baseline.update(|state| match field {
                        UsageSettingField::ScanInterval => {
                            state.scan_interval = saved.scan_interval
                        }
                        UsageSettingField::RetentionDays => {
                            state.retention_days = saved.retention_days
                        }
                    });
                    feedback.set(Some(true));
                }
                Err(_) => feedback.set(Some(false)),
            }
            busy.set(false);
        });
    };
    let submit = do_save.clone();
    ui::card(Card::Panel)
        .child(ui::heading(move || locale.text(&format!("{prefix}.title"))))
        .child(
            nsh_base::number_input()
                .test_id(prefix)
                .app_class("w-full flex-row items-center gap-2")
                .accessibility_label(move || Some(SharedString::from(locale.text(&format!("{prefix}.label")))))
                .value(draft)
                .min(f64::from(min))
                .max(f64::from(max))
                .disabled(busy)
                .input_class("flex-1 h-9 rounded-lg px-3 bg-card border border-input text-center text-foreground text-sm focus:border-ring")
                .decrement_button_class("size-9 items-center justify-center rounded-lg bg-secondary hover:bg-accent disabled:opacity-50")
                .increment_button_class("size-9 items-center justify-center rounded-lg bg-secondary hover:bg-accent disabled:opacity-50")
                .decrement_button(text("−"))
                .increment_button(text("+"))
                .on_change(move |value: &Option<f64>| {
                    draft.set(*value);
                    feedback.set(None);
                })
                .on_submit(move |_: &Option<f64>| submit()),
        )
        .child(
            controls::action(
                move || locale.text(&format!("{prefix}.save")),
                Action::Primary,
                do_save,
            )
            .disabled(move || busy.get() || valid().is_none())
            .self_start(),
        )
        .child(dynamic(move || {
            feedback.get().map(|saved| {
                if saved {
                    ui::caption(locale.text(&format!("{prefix}.successTitle")))
                } else {
                    ui::error(locale.text(&format!("{prefix}.errorTitle")))
                }
            })
        }))
}

/// NSH 可暂存小数与空白草稿。只把可精确表示且通过业务约束的整数交给服务。
fn valid_change(
    baseline: UsageSettings,
    field: UsageSettingField,
    draft: Option<f64>,
) -> Option<u16> {
    let number = draft?;
    let value = number as u16;
    if number != f64::from(value) {
        return None;
    }
    (baseline.updated(field, value).ok()? != baseline).then_some(value)
}

/// 空输入、小数、越界值与原值都不能提交，两个字段各自沿用 core 的上下限。
#[test]
fn number_drafts_must_be_changed_valid_integers() {
    let defaults = UsageSettings::default();
    for (field, saved, max) in [
        (
            UsageSettingField::ScanInterval,
            defaults.scan_interval.get(),
            MAX_SCAN_INTERVAL_MINUTES,
        ),
        (
            UsageSettingField::RetentionDays,
            defaults.retention_days.get(),
            MAX_RETENTION_DAYS,
        ),
    ] {
        let valid = |draft| valid_change(defaults, field, draft);
        assert_eq!(valid(None), None);
        for invalid in [
            0.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
            1.25,
            f64::from(saved),
            f64::from(max) + 1.0,
        ] {
            assert_eq!(valid(Some(invalid)), None);
        }
        assert_eq!(valid(Some(1.0)), Some(1));
        assert_eq!(valid(Some(f64::from(max))), Some(max));
    }
}

#[cfg(test)]
mod interaction {
    use super::*;
    use nsh_core::element::Root;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    /// 第一次返回真实业务快照，第二次拒绝保存。
    #[component]
    fn IntervalEditor() -> impl IntoElement {
        let baseline = signal(UsageSettings::default());
        let attempts = signal(0);
        let field = UsageSettingField::ScanInterval;
        let card = super::field(
            crate::locale::Locale,
            "privacy.scanInterval",
            baseline,
            field,
            move |value| {
                attempts.update(|n| *n += 1);
                if attempts.get_untracked() > 1 {
                    return Err("preferences.write.failed");
                }
                let (send, receive) = tokio::sync::oneshot::channel();
                send.send(Ok(baseline.get_untracked().updated(field, value).unwrap()))
                    .unwrap();
                Ok(receive)
            },
        );
        nsh_core::element::view().child(card).child(text(move || {
            format!(
                "saved={} attempts={}",
                baseline.get().scan_interval.get(),
                attempts.get()
            )
        }))
    }

    /// 方向键只改草稿，回车保存。拒绝时不得替换已确认值。
    #[test]
    fn keyboard_steps_only_commit_on_a_successful_receipt() {
        let root = crate::manifest::configure_root(Root::of::<IntervalEditor>());
        let mut config = EngineConfig::new(root);
        config.environment.locale = nsh_core::platform::Locale::parse("en-US").unwrap();
        config.viewport = size(px(700.0), px(640.0));
        let mut app = Headless::start(config).unwrap();
        app.settle();
        assert!(
            app.shows("saved=5 attempts=0"),
            "{:?}",
            app.screen().texts()
        );
        let input = "label:Scan interval (minutes)";
        assert_eq!(app.screen().count("role:spinbutton").unwrap(), 1);
        app.type_text(input, "").unwrap();
        app.press_key("up").unwrap();
        assert_eq!(app.screen().input_text(input).unwrap(), Some("6"));
        assert!(app.shows("saved=5 attempts=0"));
        app.press_key("enter").unwrap();
        app.wait_for("saved=6 attempts=1").unwrap();
        app.wait_for("Scan interval saved").unwrap();
        app.type_text(input, "").unwrap();
        app.press_key("up").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("Unable to save the scan interval").unwrap();
        assert!(app.shows("saved=6 attempts=2"));
    }
}

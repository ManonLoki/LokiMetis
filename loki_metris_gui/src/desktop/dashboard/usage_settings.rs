//! 扫描间隔和历史保留按字段保存，成功回执才替换当前值。

use super::{Receipt, Session, receive};
use crate::ui::{self, Action, Card};
use loki_metris_core::{UsageSettingField, UsageSettings};
use nsh_core::prelude::*;

/// 从服务读取真实设置，草稿独立保留输入及提交状态。
pub(super) fn view(session: Session) -> View {
    let ready = signal(false);
    let failed = signal(false);
    let baseline = signal(UsageSettings::default());
    let minutes = signal(String::new());
    let days = signal(String::new());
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
                        minutes.set(settings.scan_interval.get().to_string());
                        days.set(settings.retention_days.get().to_string());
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
                    ui::action(locale.label("dashboard.retry"), Action::Standard, load)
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
                    minutes,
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
                    days,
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
    locale: ui::locale::Locale,
    prefix: &'static str,
    draft: Signal<String>,
    baseline: Signal<UsageSettings>,
    field: UsageSettingField,
    save: impl Fn(u16) -> Receipt<UsageSettings> + Clone + 'static,
) -> View {
    let busy = signal(false);
    let feedback = signal(None::<bool>);
    let valid = move || {
        draft.with(|text| {
            let value = text.trim().parse::<u16>().ok()?;
            let actual = baseline.get();
            let updated = actual.updated(field, value).ok()?;
            (actual != updated).then_some(value)
        })
    };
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
            ui::field(move || locale.text(&format!("{prefix}.label")), draft)
                .on_submit(move |_: &str| submit()),
        )
        .child(
            ui::action(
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

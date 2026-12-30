//! 已认证设备状态与本地配对授权来自独立服务。

use crate::controls::{self, Action};
use super::{Page, Session};
use crate::{locale::Locale, ui::{self, Card}};
use loki_metris_core::devices::{SavedDeviceSummary, valid_pairing_code};
use loki_metris_service::usage_service::{DevicePairingRequest, DeviceView, UsageService};
use nsh_core::{element::desktop::WindowRef, prelude::*};
use std::{sync::Arc, time::Duration};

mod card;

/// 确认时始终消费开启对话框的连接票据，重连不能继承旧配对码。
#[derive(Clone, PartialEq, Eq)]
enum Dialog {
    Pair(DevicePairingRequest),
    Remove(SavedDeviceSummary),
}

#[derive(Clone)]
/// 设备页和全局配对框共享同一个无凭据快照。
pub(super) struct Devices {
    service: Option<Arc<UsageService>>,
    snapshot: Signal<DeviceView>,
    dialog: Signal<Option<Dialog>>,
    code: Signal<String>,
    submitted: Signal<bool>,
    error: Signal<Option<&'static str>>,
}

impl Devices {
    /// 创建应用级请求观察者，主动读取仅在需要显示设备列表时发生。
    pub(super) fn new(session: Session, window: WindowRef) -> Self {
        let state = Self {
            service: session.usage(),
            snapshot: signal(DeviceView::default()),
            dialog: signal(None),
            code: signal(String::new()),
            submitted: signal(false),
            error: signal(None),
        };
        let Some(service) = state.service.clone() else {
            return state;
        };
        let poll = state.clone();
        spawn(async move {
            loop {
                poll.refresh(&service, &window);
                timer(Duration::from_millis(500)).await;
            }
        });
        let reload = state.clone();
        effect(move || {
            if session.showing(Page::Devices)
                && !reload
                    .snapshot
                    .with_untracked(|state| state.loaded || state.pending)
            {
                reload.retry();
            }
        });
        state
    }

    /// 单次重试沿用已有的串行加载与监听服务。
    fn retry(&self) {
        let Some(service) = &self.service else {
            return;
        };
        let result = service
            .load_devices()
            .and_then(|()| service.start_device_service());
        self.error.set(result.err());
        self.snapshot.set(service.devices());
    }

    /// 按照实际票据和配对回执更新对话框及窗口可见性。
    fn refresh(&self, service: &UsageService, window: &WindowRef) {
        let snapshot = service.devices();
        if let Some(Dialog::Pair(current)) = self.dialog.get_untracked() {
            let submitted = self.submitted.get_untracked();
            if (submitted && !snapshot.pending && snapshot.completed == Some("paired"))
                || (!submitted && !snapshot.requests.contains(&current))
            {
                self.reset_dialog();
            }
        }
        if self.dialog.get_untracked().is_none()
            && !snapshot.pending
            && snapshot.loaded
            && let Some(request) = snapshot
                .requests
                .iter()
                .find(|request| request.device.pairing_available)
        {
            if window
                .state()
                .is_some_and(|state| !state.visible || state.minimized)
            {
                window.show();
                window.focus();
            }
            self.open(Dialog::Pair(request.clone()));
        }
        self.snapshot.set(snapshot);
    }

    /// 为当前确认事务初始化独立草稿。
    fn open(&self, dialog: Dialog) {
        if self.dialog.get_untracked().is_some() {
            return;
        }
        self.code.set(String::new());
        self.error.set(None);
        self.submitted.set(false);
        self.dialog.set(Some(dialog));
    }

    /// 及时清空短时配对码并释放当前模态。
    fn reset_dialog(&self) {
        self.code.set(String::new());
        self.submitted.set(false);
        self.dialog.set(None);
    }

    /// 关闭只撤销当前票据以及该票据触发的配对等待。
    fn cancel(&self) {
        if let Some(Dialog::Pair(request)) = self.dialog.get_untracked()
            && let Some(service) = &self.service
        {
            service.reject_device_request(&request.device.id, request.ticket);
            if self.submitted.get_untracked() && self.snapshot.with_untracked(|state| state.pairing)
            {
                service.cancel_device_activity();
            }
        }
        self.reset_dialog();
    }

    /// 提交前重新核对输入长度、票据和串行状态。
    fn confirm(&self) {
        if self.submitted.get_untracked()
            || self.snapshot.with_untracked(|snapshot| snapshot.pending)
        {
            return;
        }
        let (Some(service), Some(dialog)) = (&self.service, self.dialog.get_untracked()) else {
            return;
        };
        let pairing = matches!(dialog, Dialog::Pair(_));
        let result = match dialog {
            Dialog::Pair(request) => {
                let code = self.code.get_untracked();
                if !valid_pairing_code(&code) {
                    return;
                }
                service.pair_device_request(&request.device.id, request.ticket, code)
            }
            Dialog::Remove(device) => service.remove_device(device.id),
        };
        self.error.set(result.err());
        if result.is_ok() {
            if pairing {
                self.submitted.set(true);
                self.code.set(String::new());
            } else {
                self.reset_dialog();
            }
        }
        self.snapshot.set(service.devices());
    }

    /// 展示保存设备、连接摘要和真实操作反馈。
    pub(super) fn page(&self, session: Session) -> View {
        let locale = session.locale;
        let state = self.clone();
        let snapshot = self.snapshot;
        let open = self.clone();
        let retry = self.clone();
        view().flex_1().min_h_0().child(
            scroll().flex_1().child(
                view()
                    .app_class("p-8 gap-5")
                    .child(ui::heading(locale.label("devices.title")))
                    .child(ui::caption(locale.label("devices.subtitle")))
                    .child(dynamic(move || {
                        let snapshot = snapshot.get();
                        let mut section = view().gap_3();
                        if let Some(error) =
                            state.error.get().or(snapshot.error).or(snapshot.link_error)
                        {
                            section = section.child(ui::error(error_text(locale, error)));
                        } else if let Some(completed) = snapshot.completed {
                            section = section.child(ui::badge(locale.text(match completed {
                                "paired" => "devices.paired",
                                "restored" => "devices.recovery.restored",
                                _ => "devices.removed",
                            })));
                        }
                        if snapshot.pairing && state.dialog.get().is_none() {
                            let service = state.service.clone();
                            section = section
                                .child(ui::caption(locale.text("devices.working")))
                                .child(
                                    controls::action(
                                        locale.label("devices.cancel"),
                                        Action::Standard,
                                        move || {
                                            if let Some(service) = &service {
                                                service.cancel_device_activity();
                                            }
                                        },
                                    )
                                    .self_start(),
                                );
                        }
                        section.child(ui::heading(format!(
                            "{} · {}",
                            locale.text("devices.saved"),
                            snapshot.saved.len()
                        )))
                    }))
                    .child(dynamic(move || {
                        let current = snapshot.get();
                        if current.saved.is_empty() {
                            let mut panel = ui::card(Card::Panel).child(ui::caption(locale.text(
                                if current.loaded {
                                    "devices.noSaved"
                                } else if current.pending {
                                    "devices.loading"
                                } else {
                                    "devices.notLoaded"
                                },
                            )));
                            if !current.loaded && !current.pending {
                                let retry = retry.clone();
                                panel = panel.child(
                                    controls::action(
                                        locale.label("ui.retry"),
                                        Action::Standard,
                                        move || retry.retry(),
                                    )
                                    .self_start(),
                                );
                            } else if current.loaded {
                                panel = panel.child(ui::caption(locale.text("devices.savedHint")));
                            }
                            return panel;
                        }
                        let mut cards = view().app_class("flex-row flex-wrap gap-4");
                        for device in &current.saved {
                            let open = open.clone();
                            let selected = device.clone();
                            cards =
                                cards.child(card::paired(locale, device, &current, move || {
                                    open.open(Dialog::Remove(selected.clone()))
                                }));
                        }
                        cards
                    })),
            ),
        )
    }

    /// 配对使用原生数字输入，移除沿用同一确认窗口。
    pub(super) fn dialog(&self, locale: Locale) -> impl IntoElement {
        let state = self.clone();
        dynamic(move || {
            let dialog = state.dialog.get()?;
            let cancel = state.clone();
            let close = state.clone();
            let submit = state.clone();
            let submitted = state.submitted;
            let snapshot = state.snapshot;
            let problem = state.error;
            let code = state.code;
            let pairing = matches!(dialog, Dialog::Pair(_));
            let (title, details, name) = match &dialog {
                Dialog::Pair(request) => (
                    "devices.pairTitle",
                    "devices.pairDescription",
                    &request.device.name,
                ),
                Dialog::Remove(device) => (
                    "devices.removeTitle",
                    "devices.removeDescription",
                    &device.name,
                ),
            };
            let mut body = ui::card(Card::Panel)
                .w(px(460.0))
                .max_w(percentage(1.0))
                .child(ui::heading(locale.text(title)))
                .child(ui::caption(nsh_core::t!(details, locale = locale.code(), name = name)));
            if let Dialog::Pair(request) = dialog {
                let input = nsh_base::otp_input().length(4_u32)
                    .value(move || Some(code.get().into()))
                    .disabled(move || submitted.get() || snapshot.with(|state| state.pending))
                    .accessibility_label(locale.text("devices.codeLabel"))
                    .group_class("flex-row justify-center gap-2")
                    .cell_class("w-12 h-12 rounded-lg border border-input bg-card items-center justify-center text-xl focus:border-ring")
                    .on_change(move |digits: &SharedString| { code.set(digits.to_string()); problem.set(None); });
                body = body
                    .child(
                        ui::card(Card::Detail)
                            .child(text(request.device.name))
                            .child(ui::caption(request.device.id))
                            .child(ui::caption(
                                request
                                    .device
                                    .endpoints
                                    .first()
                                    .map_or_else(String::new, |peer| peer.ip().to_string()),
                            ))
                            .child(ui::caption(locale.label("devices.requestUnverified"))),
                    )
                    .child(input);
            }
            body = body
                .child(dynamic(move || {
                    let snapshot = snapshot.get();
                    let mut status = view().gap_2();
                    if submitted.get() && snapshot.pending {
                        status = status.child(ui::caption(locale.label("devices.working")));
                    }
                    if let Some(error) = problem
                        .get()
                        .or_else(|| submitted.get().then_some(snapshot.error).flatten())
                    {
                        status = status.child(ui::error(error_text(locale, error)));
                    }
                    status
                }))
                .child(
                    view()
                        .app_class("flex-row justify-end gap-2")
                        .child(controls::action(
                            locale.label("devices.cancel"),
                            Action::Standard,
                            move || close.cancel(),
                        ))
                        .child(
                            controls::action(
                                locale.label(if pairing {
                                    "devices.pair"
                                } else {
                                    "devices.remove"
                                }),
                                if pairing {
                                    Action::Primary
                                } else {
                                    Action::Danger
                                },
                                move || submit.confirm(),
                            )
                            .disabled(move || {
                                submitted.get()
                                    || snapshot.with(|state| state.pending)
                                    || (pairing && !code.with(|code| valid_pairing_code(code)))
                            }),
                        ),
                );
            Some(
                nsh_base::dialog()
                    .on_cancel(move || cancel.cancel())
                    .child(body),
            )
        })
    }
}

/// 设备错误只映射固定文本，避免显示对端提供的任意响应内容。
fn error_text(locale: Locale, code: &str) -> String {
    let suffix = match code {
        "device_code_invalid" => "codeInvalid",
        "device_pairing_failed" => "pairingFailed",
        "device_pairing_unavailable" => "pairingUnavailable",
        "device_timeout" => "timeout",
        "device_connection_failed" => "connectionFailed",
        "device_discovery_failed" => "discoveryFailed",
        "device_storage_corrupt" => "storageCorrupt",
        "device_storage_permissions" => "storagePermissions",
        "device_storage_failed" => "storageFailed",
        "device_not_discovered" => "notDiscovered",
        "device_request_expired" => "requestExpired",
        "device_already_saved" => "alreadySaved",
        "device_limit" => "limit",
        "device_cancelled" => "cancelled",
        "device_busy" => "busy",
        "device_protocol_invalid" => "protocolInvalid",
        _ => "unavailable",
    };
    locale.text(&format!("devices.errors.{suffix}"))
}

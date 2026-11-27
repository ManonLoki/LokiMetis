//! 设备卡片只用认证投影展示平台、网络和 Watch 状态。

use crate::ui::{self, Action, Card, locale::Locale};
use loki_metris_core::devices::{
    SavedDeviceSummary,
    companion::WatchCompanionView,
    link::{DeviceFormFactor, DevicePlatform},
    presence::{DeviceConnectionState, UnavailableReason},
};
use loki_metris_service::usage_service::DeviceView;
use nsh_core::{ResizeMode, element::ImageSrc, prelude::*};
use std::{net::SocketAddr, sync::OnceLock};

/// 按稳定设备身份呈现已认证连接，只为保存的设备提供移除入口。
pub(super) fn paired(
    locale: Locale,
    device: &SavedDeviceSummary,
    state: &DeviceView,
    remove: impl Fn() + 'static,
) -> View {
    let presence = state
        .presence
        .iter()
        .find(|presence| presence.device_id == device.id);
    let info = presence.and_then(|presence| presence.info.as_ref());
    let connection = presence.map_or(DeviceConnectionState::NotConnected, |presence| {
        presence.state
    });
    let connected = connection == DeviceConnectionState::Reachable;
    let status = locale.text(match connection {
        DeviceConnectionState::Reachable => "devices.connected",
        DeviceConnectionState::NotConnected => "devices.notConnected",
        DeviceConnectionState::Unavailable(UnavailableReason::Background) => "devices.background",
        DeviceConnectionState::Unavailable(_) => "devices.unreachable",
    });
    let name = info.map_or_else(|| device.name.clone(), |info| info.name.clone());
    let platform = info.map_or_else(
        || locale.text("devices.generic"),
        |info| match info.platform {
            DevicePlatform::Android => "Android".into(),
            DevicePlatform::Ios => "iOS".into(),
            DevicePlatform::Macos => "macOS".into(),
            DevicePlatform::Windows => "Windows".into(),
            DevicePlatform::Linux => "Linux".into(),
        },
    );
    let platform = info.map_or(platform.clone(), |info| {
        format!("{platform} · {}", info.app_version)
    });
    let mut details = view()
        .min_w_0()
        .flex_1()
        .gap_2()
        .child(ui::heading(name.clone()))
        .child(ui::caption(platform))
        .child(ui::badge(status))
        .child(ui::caption(
            presence.and_then(|presence| presence.peer).map_or_else(
                || locale.text("devices.ipPending"),
                |peer| {
                    locale
                        .text(if connected {
                            "devices.ip"
                        } else {
                            "devices.lastIp"
                        })
                        .replace("{{ip}}", &ip(peer))
                },
            ),
        ));
    if let Some(presence) = presence {
        if let Some(age) = presence.since_last_contact {
            details = details.child(ui::caption(
                locale
                    .text("devices.lastContact")
                    .replace("{{seconds}}", &age.as_secs().to_string()),
            ));
        }
        if let Some(watch) = &presence.companion {
            details = details.child(watch_card(locale, connected, watch));
        }
    }
    if connection == DeviceConnectionState::NotConnected
        && state
            .discovered
            .iter()
            .any(|candidate| candidate.id == device.id)
    {
        details = details.child(ui::caption(locale.text("devices.seen")));
    }
    let illustration = artwork(
        info.map(|info| info.platform),
        presence.and_then(|presence| presence.form_factor),
    );
    ui::card(Card::Panel)
        .min_w(px(300.0))
        .flex_1()
        .child(
            view()
                .app_class("flex-row gap-3 items-start")
                .child(
                    image(illustration)
                        .w(px(82.0))
                        .h(px(94.0))
                        .flex_shrink_0()
                        .object_fit(ResizeMode::Contain)
                        .label(
                            locale
                                .text("devices.illustration")
                                .replace("{{name}}", &name),
                        ),
                )
                .child(details),
        )
        .child(
            ui::action(locale.label("devices.remove"), Action::Danger, remove)
                .disabled(state.pending)
                .accessibility_label(format!("{} {name}", locale.text("devices.remove")))
                .self_end(),
        )
}

/// 地址显示保留 IPv6 接口作用域，以便区分同名链路地址。
fn ip(peer: SocketAddr) -> String {
    match peer {
        SocketAddr::V6(value) if value.scope_id() != 0 => {
            format!("{}%{}", value.ip(), value.scope_id())
        }
        peer => peer.ip().to_string(),
    }
}

/// 附属 Watch 的同步状态同时取决于手机连接与 Watch 回执。
fn watch_card(locale: Locale, connected: bool, watch: &WatchCompanionView) -> View {
    let status = locale.text(if connected && watch.reachable {
        "devices.watch.connected"
    } else {
        "devices.watch.unavailable"
    });
    let sync = watch.since_last_sync.map_or_else(
        || locale.text("devices.watch.noSync"),
        |age| {
            locale
                .text("devices.watch.lastSync")
                .replace("{{seconds}}", &age.as_secs().to_string())
        },
    );
    let mut details = view()
        .gap_1()
        .child(text(format!("Watch · {}", watch.info.name)))
        .child(ui::caption(format!(
            "watchOS · {} · {}",
            watch.info.app_version,
            locale.text("devices.watch.viaPhone")
        )))
        .child(ui::badge(status))
        .child(ui::caption(sync));
    if let Some(age) = watch.since_last_contact {
        details = details.child(ui::caption(
            locale
                .text("devices.lastContact")
                .replace("{{seconds}}", &age.as_secs().to_string()),
        ));
    }
    static WATCH: OnceLock<ImageSrc> = OnceLock::new();
    let picture = WATCH
        .get_or_init(|| {
            ui::encoded_image(
                "image/png",
                include_bytes!("../../../assets/devices/watch.png"),
            )
        })
        .clone();
    ui::card(Card::Detail)
        .flex_row()
        .items_start()
        .child(
            image(picture)
                .w(px(40.0))
                .h(px(48.0))
                .object_fit(ResizeMode::Contain)
                .label(
                    locale
                        .text("devices.illustration")
                        .replace("{{name}}", &watch.info.name),
                ),
        )
        .child(details)
}

/// 仅使用已认证平台和形态选图，缺少对应资源时使用通用图标。
fn artwork(platform: Option<DevicePlatform>, form: Option<DeviceFormFactor>) -> ImageSrc {
    static PICTURES: [OnceLock<ImageSrc>; 8] = [const { OnceLock::new() }; 8];
    let (index, image): (usize, Option<&[u8]>) = match (platform, form) {
        (Some(DevicePlatform::Ios), Some(DeviceFormFactor::Phone)) => (
            0,
            Some(include_bytes!("../../../assets/devices/iphone.png")),
        ),
        (Some(DevicePlatform::Ios), Some(DeviceFormFactor::Tablet)) => {
            (1, Some(include_bytes!("../../../assets/devices/ipad.png")))
        }
        (Some(DevicePlatform::Android), Some(DeviceFormFactor::Phone)) => (
            2,
            Some(include_bytes!("../../../assets/devices/android-phone.png")),
        ),
        (Some(DevicePlatform::Android), Some(DeviceFormFactor::Tablet)) => (
            3,
            Some(include_bytes!("../../../assets/devices/android-tablet.png")),
        ),
        (Some(DevicePlatform::Windows), _) => (
            4,
            Some(include_bytes!("../../../assets/devices/windows-laptop.png")),
        ),
        (Some(DevicePlatform::Macos), _) => (
            5,
            Some(include_bytes!("../../../assets/devices/mac-laptop.png")),
        ),
        (Some(DevicePlatform::Linux), _) => (
            6,
            Some(include_bytes!("../../../assets/devices/linux-laptop.png")),
        ),
        _ => (7, None),
    };
    PICTURES[index]
        .get_or_init(|| {
            image.map_or_else(
                || ImageSrc::svg_markup(include_str!("../../../assets/icons/devices.svg")),
                |bytes| ui::encoded_image("image/png", bytes),
            )
        })
        .clone()
}

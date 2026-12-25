//! `设备互联`分页：跨设备流转总开关、剪贴板/通知/投屏流转分项开关、设备类型标识与互传接收目录管理。

use crate::gpui_app::components::tokens::{FONT_BODY_LG, FONT_CAPTION};
use std::path::PathBuf;

use gpui::{div, prelude::*, px, Context};

use super::{layout::card, ControlCenterModal};
use crate::application_api::SystemApi;
use crate::gpui_app::components::{
    ui_button, ui_section_label, ui_switch_row, ui_switch_row_enabled, ButtonSize, ButtonVariant,
};
use crate::gpui_app::theme::ThemePalette;

impl ControlCenterModal {
    pub(super) fn render_control_tab_interconnect(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let flow_enabled = self.snapshot(cx).cross_device_flow_enabled;
        let save_dir = self.snapshot(cx).mishare_save_dir.clone();
        let save_dir_to_open = PathBuf::from(&save_dir);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(card(palette).child(ui_switch_row(
                "ctrl-cross-device-flow-switch",
                "Пересылка между устройствами",
                Some("Автоматическое обнаружение устройств того же аккаунта Xiaomi и поддержание соединения"),
                flow_enabled,
                true,
                palette,
                cx.listener(|this, _, _, cx| {
                    let next = !this.snapshot(cx).cross_device_flow_enabled;
                    this.update_setting(
                        |snapshot| snapshot.cross_device_flow_enabled = next,
                        move |client| async move {
                            client.settings().set_cross_device_flow_enabled(next).await
                        },
                        Some(if next {
                            "Пересылка между устройствами включена"
                        } else {
                            "Пересылка между устройствами выключена, локальный интерконнект приостановлен"
                        }),
                        "Не удалось сохранить переключатель пересылки",
                        cx,
                    );
                }),
            )))
            .child(
                card(palette)
                    .child(ui_switch_row_enabled(
                        "ctrl-clipboard-sync-switch",
                        "Синхронизировать буфер обмена",
                        None,
                        self.snapshot(cx).clipboard_sync_enabled,
                        flow_enabled,
                        false,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            let next = !this.snapshot(cx).clipboard_sync_enabled;
                            this.update_setting(
                                |snapshot| snapshot.clipboard_sync_enabled = next,
                                move |client| async move {
                                    client.settings().set_clipboard_sync_enabled(next).await
                                },
                                Some(if next {
                                    "Синхронизация буфера между устройствами включена"
                                } else {
                                    "Синхронизация буфера между устройствами выключена"
                                }),
                                "Не удалось сохранить настройки синхронизации буфера",
                                cx,
                            );
                        }),
                    ))
                    .child(ui_switch_row_enabled(
                        "ctrl-notification-relay-switch",
                        "Уведомления",
                        None,
                        self.snapshot(cx).notification_relay_enabled,
                        flow_enabled,
                        false,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            let next = !this.snapshot(cx).notification_relay_enabled;
                            this.update_setting(
                                |snapshot| snapshot.notification_relay_enabled = next,
                                move |client| async move {
                                    client.settings().set_notification_relay_enabled(next).await
                                },
                                Some(if next {
                                    "Пересылка уведомлений между устройствами включена"
                                } else {
                                    "Пересылка уведомлений между устройствами выключена"
                                }),
                                "Не удалось сохранить настройки пересылки уведомлений",
                                cx,
                            );
                        }),
                    ))
                    .child(ui_switch_row_enabled(
                        "ctrl-mirror-relay-switch",
                        "Трансляция и пересылка приложений",
                        None,
                        self.snapshot(cx).mirror_relay_enabled,
                        flow_enabled,
                        true,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            let next = !this.snapshot(cx).mirror_relay_enabled;
                            this.update_setting(
                                |snapshot| snapshot.mirror_relay_enabled = next,
                                move |client| async move {
                                    client.settings().set_mirror_relay_enabled(next).await
                                },
                                Some(if next {
                                    "Трансляция и пересылка приложений включены"
                                } else {
                                    "Трансляция и пересылка приложений выключены"
                                }),
                                "Не удалось сохранить настройки трансляции",
                                cx,
                            );
                        }),
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(ui_section_label("Устройство и приём", palette))
                    .child(
                        card(palette)
                            .child(self.device_mode_row(palette, cx))
                            .when(self.can_show_join_code(cx), |card| {
                                card.child(self.join_code_row(palette, cx))
                            })
                            .child(
                                div()
                                    .w_full()
                                    .py_2()
                                    .min_h(px(46.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_4()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .flex()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_size(px(FONT_BODY_LG))
                                                    .text_color(palette.text_primary)
                                                    .child("Папка приёма MiShare"),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(FONT_CAPTION))
                                                    .text_color(palette.text_secondary)
                                                    .child(save_dir),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                ui_button(
                                                    "ctrl-open-save-dir-btn",
                                                    "Открыть",
                                                    ButtonVariant::Subtle,
                                                    ButtonSize::Sm,
                                                    palette,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if let Err(err) = SystemApi::open_local_path(
                                                        &save_dir_to_open,
                                                    ) {
                                                        this.show_toast(
                                                            format!("Не удалось открыть каталог: {err}"),
                                                            cx,
                                                        );
                                                    }
                                                })),
                                            )
                                            .child(
                                                ui_button(
                                                    "ctrl-change-save-dir-btn",
                                                    "Изменить",
                                                    ButtonVariant::Subtle,
                                                    ButtonSize::Sm,
                                                    palette,
                                                )
                                                .debug_selector(|| "settings-change-folder".into())
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.pick_mishare_save_dir(cx);
                                                })),
                                            ),
                                    ),
                            ),
                    ),
            )
            .child(self.network_preferences(palette, cx))
    }
}

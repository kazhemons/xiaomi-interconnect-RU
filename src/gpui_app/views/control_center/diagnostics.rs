//! 诊断页的无线电状态。保留本机展示细节，复制与打包统一使用安全摘要。

use crate::gpui_app::components::tokens::{FONT_BODY_LG, FONT_BODY_SM, FONT_CAPTION};
use gpui::{
    div, px, Context, Div, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
};

use super::{layout::card, ControlCenterModal};
use crate::gpui_app::components::{ui_button, ui_kv_row_with_color, ButtonSize, ButtonVariant};
use crate::gpui_app::theme::ThemePalette;

/// 只读展示本机两块无线电（蓝牙 / Wi-Fi）的能力与运行时状态。
///
/// 页面按无线电分组，不按数据来源分组：蓝牙相关条目（状态、能力、已发现设备）
/// 全部位于「蓝牙 (BLE)」段落内，Wi-Fi / Wi-Fi Direct 相关条目位于「局域网与 Wi-Fi
/// Direct」段落内。每个段落标题右侧提供独立「复制」，页面顶部提供「复制全部」。
///
/// 设备与无线电状态共用同一轮采样，复制时省略地址、网络名称及原始错误。
impl ControlCenterModal {
    pub(super) fn copy_all_button(
        &self,
        palette: ThemePalette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let summary = self.client.diagnostics().summary(&self.snapshot(cx));
        ui_button(
            "diag-copy-all-btn",
            "Копировать всё",
            ButtonVariant::Ghost,
            ButtonSize::Md,
            palette,
        )
        .debug_selector(|| "settings-copy-all".into())
        .text_color(palette.accent)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.services
                .copy_text_with_toast(summary.clone(), "Вся диагностика скопирована", cx);
        }))
    }

    pub(super) fn render_control_tab_diagnostics(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let val_col = palette.text_primary;
        let muted = palette.text_muted;
        let ok_col = palette.connected;
        let snapshot = self.snapshot(cx);
        let ble = &snapshot.ble;
        let p2p = &snapshot.p2p;

        let ble_line = self.client.diagnostics().ble_summary(ble);
        let p2p_line = self.client.diagnostics().p2p_summary(p2p);

        let (radio, radio_color): (String, Hsla) = match ble.radio_on {
            Some(true) => ("Включено".to_owned(), ok_col),
            Some(false) => ("Выключено".to_owned(), muted),
            None => ("Неизвестно".to_owned(), muted),
        };
        let flag = |supported: bool| -> (String, Hsla) {
            if supported {
                ("Поддерживается".to_owned(), ok_col)
            } else {
                ("Не поддерживается".to_owned(), muted)
            }
        };
        let (observe, observe_col) = flag(ble.observe);
        let (connect, connect_col) = flag(ble.connect);
        let (serve, serve_col) = flag(ble.serve);
        let (adv_mfg, adv_mfg_col) = flag(ble.advertise_manufacturer);
        let (adv_conn, adv_conn_col) = flag(ble.advertise_connectable);
        let (ext_adv, ext_adv_col) = flag(ble.extended_advertising);
        let mtu = ble
            .mtu_hint
            .map(|mtu| format!("{mtu} байт (согласовано стеком)"))
            .unwrap_or_else(|| "Платформа не предоставляет".to_owned());

        // Wi-Fi Direct：手机建组、本机按普通 WPA2-PSK 站点加入。
        let (p2p_state, p2p_state_color): (String, Hsla) = if p2p.is_ready() {
            (p2p.state_label().to_owned(), ok_col)
        } else if p2p.state == "failed" {
            (p2p.state_label().to_owned(), palette.danger)
        } else {
            (p2p.state_label().to_owned(), muted)
        };
        let medium_color: Hsla = if p2p.advertised_medium { ok_col } else { muted };
        let (join_text, join_color): (String, Hsla) = match p2p.last_join.as_ref() {
            None => (p2p.last_join_label(), muted),
            Some(join) if join.succeeded() => (p2p.last_join_label(), ok_col),
            Some(_) => (p2p.last_join_label(), palette.danger),
        };
        let last_error = p2p
            .last_join
            .as_ref()
            .map(|join| clip(join.error.trim(), 60))
            .filter(|error| !error.is_empty())
            .unwrap_or_else(|| "—".to_owned());

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        section_header("Bluetooth (BLE)", palette).child(
                            ui_button(
                                "diag-copy-ble-btn",
                                "Копировать",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                palette,
                            )
                            .debug_selector(|| "settings-copy-ble".into())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.services.copy_text_with_toast(
                                        ble_line.clone(),
                                        "BLE-диагностика скопирована",
                                        cx,
                                    );
                                },
                            )),
                        ),
                    )
                    .child(
                        card(palette)
                            .child(card_header("Состояние работы", ble.state_label(), palette))
                            .child(row(
                                palette,
                                "Причина",
                                if ble.reason.is_empty() {
                                    "—".to_owned()
                                } else {
                                    ble.reason.clone()
                                },
                                if ble.reason.is_empty() {
                                    muted
                                } else {
                                    val_col
                                },
                                false,
                            ))
                            .child(row(
                                palette,
                                "Адаптер",
                                ble.adapter
                                    .clone()
                                    .unwrap_or_else(|| "Платформа не предоставляет".to_owned()),
                                if ble.adapter.is_some() {
                                    val_col
                                } else {
                                    muted
                                },
                                false,
                            ))
                            .child(row(
                                palette,
                                "Адрес адаптера",
                                if ble.adapter_address.is_empty() {
                                    "—".to_owned()
                                } else {
                                    ble.adapter_address.clone()
                                },
                                if ble.adapter_address.is_empty() {
                                    muted
                                } else {
                                    val_col
                                },
                                false,
                            ))
                            .child(row(palette, "Bluetooth-радио", radio, radio_color, false))
                            .child(row(
                                palette,
                                "Наблюдаемые устройства",
                                ble.observed_devices.to_string(),
                                val_col,
                                false,
                            ))
                            .child(row(
                                palette,
                                "Удалённая сторона аутентифицирована",
                                ble.authenticated_peers.to_string(),
                                val_col,
                                false,
                            ))
                            .child(row(
                                palette,
                                "Канал буфера обмена готов",
                                if ble.clipboard_ready {
                                    "Да".to_owned()
                                } else if snapshot.devices.iter().any(|d| d.has_wlan()) {
                                    // 同网时剪贴板投递优先走 WLAN（clipboard_sync.rs）；BLE 周期拉取兜底继续。
                                    // 此处仅表示 BLE 通道尚未完成首次成功拉取。
                                    "Нет (приоритет Wi-Fi)".to_owned()
                                } else {
                                    "Нет".to_owned()
                                },
                                if ble.clipboard_ready { ok_col } else { muted },
                                false,
                            ))
                            .child(row(
                                palette,
                                "Получение длинного текста",
                                if ble.long_text_refusals == 0 && ble.wlan_deliveries == 0 {
                                    "Не происходило".to_owned()
                                } else {
                                    // BLE 计数表示连续两次 GATT 拉取均未取得正文，不代表手机一律拒绝。
                                    format!(
                                        "WLAN: успешно {} раз / BLE без тела: {} раз",
                                        ble.wlan_deliveries, ble.long_text_refusals
                                    )
                                },
                                muted,
                                true,
                            )),
                    )
                    .child(
                        card(palette)
                            .child(card_header("Возможности протокола", "Сообщается Bluetooth-стеком платформы", palette))
                            .child(row(
                                palette,
                                "Сканирование вещания (observe)",
                                observe,
                                observe_col,
                                false,
                            ))
                            .child(row(
                                palette,
                                "GATT central (connect)",
                                connect,
                                connect_col,
                                false,
                            ))
                            .child(row(
                                palette,
                                "GATT peripheral (serve)",
                                serve,
                                serve_col,
                                false,
                            ))
                            .child(row(
                                palette,
                                "Вещание данных производителя (0x038F)",
                                adv_mfg,
                                adv_mfg_col,
                                false,
                            ))
                            .child(row(palette, "Вещание доступно для подключения", adv_conn, adv_conn_col, false))
                            .child(row(palette, "Расширенное вещание", ext_adv, ext_adv_col, false))
                            .child(row(palette, "MTU", mtu, muted, true)),
                    )
                    .child({
                        let mut card = card(palette).child(card_header(
                            "Обнаруженные устройства",
                            "Обнаруженный BLE-адрес может измениться",
                            palette,
                        ));
                        if ble.observed.is_empty() {
                            card = card.child(row(
                                palette,
                                "Состояние",
                                "Пока нет (ожидание вещания телефона)".to_owned(),
                                muted,
                                true,
                            ));
                        } else {
                            for device in &ble.observed {
                                let entry = div()
                                    .w_full()
                                    .py_2()
                                    .min_h(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3();
                                card = card.child(
                                    entry
                                        .child(
                                            div()
                                                .text_size(px(FONT_BODY_SM))
                                                .text_color(val_col)
                                                .child(device.device_id.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(FONT_CAPTION))
                                                .text_color(muted)
                                                .child(device.address.clone()),
                                        ),
                                );
                            }
                        }
                        card
                    }),
            )
            .child(
                div()
                    .w_full()
                    .pt_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        section_header("Локальная сеть и Wi-Fi Direct", palette).child(
                            ui_button(
                                "diag-copy-p2p-btn",
                                "Копировать",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                palette,
                            )
                            .debug_selector(|| "settings-copy-wifi".into())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.services.copy_text_with_toast(
                                        p2p_line.clone(),
                                        "Wi-Fi-диагностика скопирована",
                                        cx,
                                    );
                                },
                            )),
                        ),
                    )
                    .child(
                        card(palette)
                            .child(card_header("Идентичность устройства", "Протоколы и политика передачи этого компьютера", palette))
                            .children(super::device_profile::diagnostic_rows(snapshot.device_profile)
                                .into_iter().map(|(key, value)| row(palette, key, value, val_col, false)))
                            .child(card_header(
                                "Wi-Fi Direct (P2P)",
                                "Группу создаёт телефон, этот компьютер присоединяется",
                                palette,
                            ))
                            .child(row(palette, "Состояние", p2p_state, p2p_state_color, false))
                            .child(row(
                                palette,
                                "Причина",
                                if p2p.reason.is_empty() {
                                    "—".to_owned()
                                } else {
                                    clip(&p2p.reason, 60)
                                },
                                muted,
                                false,
                            ))
                            .child(row(palette, "Бэкенд", p2p.backend_label(), val_col, false))
                            .child(row(
                                palette,
                                "Сетевой адаптер",
                                if p2p.interface.is_empty() {
                                    "—".to_owned()
                                } else {
                                    p2p.interface.clone()
                                },
                                if p2p.interface.is_empty() {
                                    muted
                                } else {
                                    val_col
                                },
                                false,
                            ))
                            .child(row(
                                palette,
                                "Wi-Fi-адрес этого компьютера",
                                if p2p.wifi_mac.is_empty() {
                                    "—".to_owned()
                                } else {
                                    p2p.wifi_mac.clone()
                                },
                                if p2p.wifi_mac.is_empty() {
                                    muted
                                } else {
                                    val_col
                                },
                                false,
                            ))
                            .child(row(palette, "Текущий канал", p2p.channel_label(), muted, false))
                            .child(row(
                                palette,
                                "Удалённая сторона в локальной сети",
                                if p2p.lan_peer {
                                    "Да (приоритет локальной сети)".to_owned()
                                } else {
                                    "Нет".to_owned()
                                },
                                if p2p.lan_peer { ok_col } else { muted },
                                false,
                            ))
                            .child(row(
                                palette,
                                "Объявить P2P-канал",
                                p2p.advertised_medium_label(),
                                medium_color,
                                false,
                            ))
                            .child(row(
                                palette,
                                "Приоритет канала",
                                p2p.preference_label().to_owned(),
                                muted,
                                false,
                            ))
                            .child(row(palette, "Последнее подключение", join_text, join_color, false))
                            .child(row(
                                palette,
                                "Участие в статистике",
                                p2p.join_stats_label(),
                                muted,
                                false,
                            ))
                            .child(row(palette, "Недавние ошибки", last_error, muted, true)),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .px_4()
                    .pt_0p5()
                    .text_size(px(FONT_CAPTION))
                    .text_color(muted)
                    .child("Если возможность «не поддерживается», соответствующий сервис автоматически использует канал локальной сети."),
            )
    }
}

/// 无线电分组栏目标题行，右侧挂载分段复制按钮。
fn section_header(title: &'static str, palette: ThemePalette) -> Div {
    div()
        .w_full()
        .pl_4()
        .pr_1()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .text_size(px(FONT_BODY_LG))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.text_primary)
                .child(title),
        )
}

/// 卡片右侧保留当前状态或能力来源，过长时优先保留标题。
fn card_header(title: &'static str, subtitle: &str, palette: ThemePalette) -> Div {
    div()
        .w_full()
        .h(px(46.0))
        .border_b_1()
        .border_color(palette.surface_hover)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(FONT_BODY_LG))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.text_primary)
                .child(title),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(FONT_CAPTION))
                .text_color(palette.text_secondary)
                .child(subtitle.to_owned()),
        )
}

/// 紧凑只读诊断键值行，直接复用全局 `ui_kv_row_with_color` 原语。
fn row(
    palette: ThemePalette,
    label: &'static str,
    value: String,
    value_color: Hsla,
    last: bool,
) -> Div {
    ui_kv_row_with_color(label, &value, value_color, palette, last)
        .py_1p5()
        .min_h(px(38.0))
}

/// 按字符数截断过长文本，保证单行不撑破卡片。
fn clip(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    let mut clipped: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    clipped.push('…');
    clipped
}

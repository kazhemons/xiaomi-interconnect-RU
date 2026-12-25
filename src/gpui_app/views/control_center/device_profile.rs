//! 身份切换需经过后台证书预检；仅偏好开关乐观更新，身份选择以后台确认结果为准。

use super::{layout::card, ControlCenterModal};
use crate::application_api::{DeviceMode, DeviceProfileState, MacBookCredentials, TransferPreferences};
use crate::gpui_app::store::Confirmable;
use crate::gpui_app::views::page::WorkspacePage;
use crate::gpui_app::{
    components::{
        tokens::{FONT_BODY_LG, FONT_CAPTION},
        ui_button, ui_section_label, ui_segmented_control, ui_switch_row_enabled,
        ButtonSize, ButtonVariant, SegmentedOption, SegmentedSize,
    },
    theme::ThemePalette,
};
use gpui::{div, prelude::*, px, Context, Div};

fn macbook_status(state: MacBookCredentials) -> &'static str {
    match state {
        MacBookCredentials::SignedOut => "После входа доступна проверка сертификата MacBook",
        MacBookCredentials::Missing => "Нет отдельного сертификата MacBook или архива",
        MacBookCredentials::Present => "При переключении будет проверен сертификат MacBook",
        MacBookCredentials::Invalid => "Проверка идентичности MacBook не пройдена",
        MacBookCredentials::Ready => "Идентичность MacBook готова",
    }
}

pub(super) fn diagnostic_rows(state: DeviceProfileState) -> [(&'static str, String); 3] {
    let ready = if state.identity_ready { "Готово" } else { "Не готово" };
    let network = if state.preferences.prevent_wifi_switch {
        "Запретить переключение Wi-Fi"
    } else if !state.preferences.allow_cross_network {
        "Прямое подключение между сетями выключено"
    } else if state.confirm_network_switch {
        "Подтверждение перед каждой сменой сети"
    } else {
        "Автосогласование в режиме совместимости"
    };
    [
        ("Текущая идентичность", format!("Тип {} · тип сертификата {} · {ready}",
            state.mode.device_type(), state.mode.certificate_type())),
        ("Отдельный архив", macbook_status(state.macbook_credentials).into()),
        ("Сетевая политика", network.into()),
    ]
}

impl ControlCenterModal {
    pub(super) fn device_mode_row(&self, palette: ThemePalette, cx: &Context<Self>) -> Div {
        let profile = self.snapshot(cx).device_profile;
        let options = [
            (DeviceMode::XiaomiPc, "Компьютер Xiaomi"),
            (DeviceMode::MacBook, "MacBook"),
            (DeviceMode::XiaomiPad, "Планшет Xiaomi"),
        ].into_iter().enumerate().map(|(idx, (mode, label))| SegmentedOption {
            id: ("ctrl-device-mode", idx).into(),
            label: label.into(),
            selected: profile.mode == mode,
            on_click: Box::new(cx.listener(move |this, _, _, cx| {
                if this.setting_in_progress || this.snapshot(cx).device_profile.mode == mode {
                    return;
                }
                this.join_code.hide();
                this.clear_confirmation(cx);
                this.update_setting(
                    |_| {},
                    move |client| async move { client.settings().set_device_mode(mode).await },
                    Some("Идентичность устройства сменена"),
                    "Не удалось сменить идентификацию устройства",
                    cx,
                );
            })),
        }).collect();
        let protocol = match profile.mode {
            DeviceMode::XiaomiPc => "Совместимый протокол PC Manager",
            DeviceMode::MacBook => "Протокол интерконнекта Mac",
            DeviceMode::XiaomiPad => "Протокол для планшетов",
        };
        let status = match profile.macbook_credentials {
            MacBookCredentials::SignedOut => "Не выполнено",
            MacBookCredentials::Missing => "MacBook не настроен",
            MacBookCredentials::Present => "MacBook: ожидает проверки",
            MacBookCredentials::Invalid => "Проверка MacBook не пройдена",
            MacBookCredentials::Ready => "Готово",
        };
        let description = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_0p5()
            .child(
                div()
                    .debug_selector(|| "settings-device-mode-title".into())
                    .text_size(px(FONT_BODY_LG))
                    .text_color(palette.text_primary)
                    .child("Идентичность устройства"),
            )
            .child(
                div()
                    .debug_selector(|| "settings-device-mode-summary".into())
                    .text_size(px(FONT_CAPTION))
                    .text_color(palette.text_secondary)
                    .child(format!("{protocol} · {status}")),
            );
        div()
            .w_full()
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .border_b_1()
            .border_color(palette.surface_hover)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(description)
                    .child(
                        ui_segmented_control(SegmentedSize::Md, false, palette, options)
                            .debug_selector(|| "settings-device-mode".into())
                            .bg(palette.subtle_btn_hover),
                    ),
            )
            .when(
                profile.macbook_credentials == MacBookCredentials::Missing
                    && self.snapshot(cx).logged_in,
                |row| row.child(self.enrolment_row(palette, cx)),
            )
    }

    fn enrolment_row(&self, palette: ThemePalette, cx: &Context<Self>) -> Div {
        let generation = self.client.account().generation();
        let key = format!("macbook-enrol-{generation}");
        let confirming = self.confirm.as_deref() == Some(&key);
        let label = if confirming { "Подтвердить запрос в Xiaomi" } else { "Запросить отдельный сертификат" };
        div().w_full().flex().items_center().justify_between().gap_2().py_1()
            .child(div().flex_1().min_w_0().text_size(px(FONT_CAPTION)).text_color(palette.text_secondary)
                .child(if confirming {
                    "Текущий аккаунт Xiaomi запросит новый сертификат MacBook; сертификат компьютера сохранится."
                } else {
                    "Первичное использование MacBook требует отдельного авторизованного запроса; смена идентичности не подаёт запрос автоматически."
                }))
            .child(ui_button("ctrl-enrol-macbook", label,
                if confirming { ButtonVariant::AccentTint } else { ButtonVariant::Subtle },
                ButtonSize::Sm, palette)
                .debug_selector(|| "settings-enrol-macbook".into())
                .on_click(cx.listener(move |view, event: &gpui::ClickEvent, _, cx| {
                    // 确认说明必须已绘制，首次点击后的连击不能直接触发网络申请。
                    if event.click_count() > 1 || view.setting_in_progress
                        || view.client.account().generation() != generation
                        || view.snapshot(cx).device_profile.macbook_credentials != MacBookCredentials::Missing
                        || confirming != (view.confirm.as_deref() == Some(key.as_str()))
                        || !view.request_confirm(key.clone(), cx)
                    {
                        return;
                    }
                    view.show_toast("Запрос отдельного сертификата MacBook", cx);
                    view.update_setting(
                        |_| {},
                        move |client| async move { client.settings().enrol_new_macbook(generation).await },
                        Some("Отдельный сертификат MacBook готов"), "Не удалось запросить отдельный сертификат", cx,
                    );
                })))
    }

    fn change_preferences(&mut self, change: impl FnOnce(&mut TransferPreferences), cx: &mut Context<Self>) {
        let profile = self.snapshot(cx).device_profile;
        let mut preferences = profile.preferences;
        change(&mut preferences);
        self.update_setting(
            |snapshot| {
                snapshot.device_profile.preferences = preferences;
                snapshot.device_profile.confirm_network_switch = true;
            },
            move |client| async move {
                client.settings().set_transfer_preferences(profile.mode, preferences).await
            },
            None, "Не удалось сохранить настройки сети и прямого подключения", cx,
        );
    }

    pub(super) fn network_preferences(&self, palette: ThemePalette, cx: &Context<Self>) -> Div {
        let state = self.snapshot(cx).device_profile;
        let preferences = state.preferences;
        let cross_network = if preferences.prevent_wifi_switch {
            "Сначала отключите запрет автоматического переключения Wi-Fi"
        } else if state.confirm_network_switch {
            "Запрос перед каждой сменой сети; после завершения — попытка восстановить исходную сеть"
        } else {
            "Сейчас автосогласование; после изменения предпочтений — запрос перед каждой сменой сети"
        };
        div().w_full().flex().flex_col()
            .child(ui_section_label("Сеть и прямое подключение", palette))
            .child(card(palette)
                .child(ui_switch_row_enabled(
                    "ctrl-prefer-lan", "Предпочитать локальную сеть", None, preferences.prefer_lan,
                    !self.setting_in_progress, false, palette, cx.listener(|this, _, _, cx| {
                        this.change_preferences(|p| p.prefer_lan = !p.prefer_lan, cx);
                    }),
                ))
                .child(ui_switch_row_enabled(
                    "ctrl-protect-wifi", "Запретить автоматическое переключение текущего Wi-Fi", Some("Применяется к передаче файлов и прямому подключению трансляции; ручное подключение к точке доступа не затрагивается"),
                    preferences.prevent_wifi_switch, !self.setting_in_progress, false, palette,
                    cx.listener(|this, _, _, cx| {
                        this.change_preferences(|p| p.prevent_wifi_switch = !p.prevent_wifi_switch, cx);
                    }),
                ))
                .child(ui_switch_row_enabled(
                    "ctrl-cross-network", "Разрешить смену сети при прямом подключении", Some(cross_network),
                    preferences.allow_cross_network && !preferences.prevent_wifi_switch,
                    !self.setting_in_progress && !preferences.prevent_wifi_switch, true, palette,
                    cx.listener(|this, _, _, cx| {
                        this.change_preferences(|p| p.allow_cross_network = !p.allow_cross_network, cx);
                    }),
                )))
    }
}

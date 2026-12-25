//! 组网码由用户主动展示。隐藏或刷新时递增代次，迟到的 IPC 应答不能重新打开二维码。

use super::ControlCenterModal;
use crate::application_api::DeviceMode;
use crate::gpui_app::components::{
    tokens::{FONT_BODY_LG, FONT_CAPTION}, ui_button, ButtonSize, ButtonVariant,
};
use crate::gpui_app::theme::ThemePalette;
use gpui::{div, img, prelude::*, px, Context, Div, Image, ImageFormat, ObjectFit};
use std::{sync::Arc, time::Duration};

#[derive(Default)]
pub(super) struct JoinPanel {
    revision: u64,
    loading: bool,
    image: Option<Arc<Image>>,
}

impl JoinPanel {
    pub(super) fn hide(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.loading = false;
        self.image = None;
    }
}

impl ControlCenterModal {
    pub(super) fn can_show_join_code(&self, cx: &Context<Self>) -> bool {
        let snapshot = self.snapshot(cx);
        snapshot.logged_in && snapshot.cross_device_flow_enabled
            && snapshot.device_profile.mode == DeviceMode::MacBook
            && snapshot.device_profile.identity_ready
    }

    fn present_join_code(&mut self, cx: &mut Context<Self>) {
        if !self.can_show_join_code(cx) || self.setting_in_progress {
            return;
        }
        self.join_code.hide();
        self.join_code.loading = true;
        let revision = self.join_code.revision;
        let client = self.client.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = client.settings().device_join_code().await;
            let Ok(Some(scope)) = this.update(cx, |view, cx| {
                if view.join_code.revision != revision || !view.can_show_join_code(cx) {
                    return None;
                }
                view.join_code.loading = false;
                cx.notify();
                match result {
                    Ok(code) => {
                        view.join_code.image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, code.png)));
                        Some(code.scope)
                    }
                    Err(error) => {
                        view.show_toast(error.to_string(), cx);
                        None
                    }
                }
            }) else { return };
            // 展示期限仅限制界面可见时间，不能让已拍下的发现地址失效。
            let expiry = this.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                let _ = expiry.update(cx, |view, cx| {
                    if view.join_code.revision == revision {
                        view.join_code.hide();
                        cx.notify();
                    }
                });
            }).detach();
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                if !this.read_with(cx, |view, _| view.join_code.revision == revision).unwrap_or(false) {
                    break;
                }
                if !client.settings().is_join_code_current(scope).await.unwrap_or(false) {
                    let _ = this.update(cx, |view, cx| {
                        if view.join_code.revision == revision {
                            view.join_code.hide();
                            view.show_toast("Информация о сети изменилась — сгенерируйте QR-код заново", cx);
                            cx.notify();
                        }
                    });
                    break;
                }
            }
        }).detach();
    }

    pub(super) fn join_code_row(&self, palette: ThemePalette, cx: &Context<Self>) -> Div {
        let visible = self.join_code.image.is_some();
        let label = if self.join_code.loading { "Отмена" } else if visible { "Скрыть" } else { "Показать QR-код" };
        div().w_full().py_2().flex().flex_col().gap_2()
            .border_b_1().border_color(palette.surface_hover)
            .child(div().flex().items_center().justify_between().gap_2()
                .child(div().flex().flex_col().gap_1().min_w_0().flex_1()
                    .child(div().text_color(palette.text_primary).text_size(px(FONT_BODY_LG))
                        .child("Добавить устройство по QR-коду"))
                    .child(div().text_color(palette.text_secondary).text_size(px(FONT_CAPTION))
                        .child("Сканируйте устройством на HyperOS 3 или новее с тем же аккаунтом и в той же сети")))
                .when(visible, |row| row.child(ui_button("join-refresh", "Обновить",
                    ButtonVariant::Subtle, ButtonSize::Sm, palette)
                    .on_click(cx.listener(|view, _, _, cx| view.present_join_code(cx)))))
                .child(ui_button("join-toggle", label, ButtonVariant::Subtle, ButtonSize::Sm, palette)
                    .debug_selector(|| "settings-join-toggle".into())
                    .on_click(cx.listener(|view, _, _, cx| {
                        if view.join_code.loading || view.join_code.image.is_some() {
                            view.join_code.hide();
                            cx.notify();
                        } else {
                            view.present_join_code(cx);
                        }
                    }))))
            .when_some(self.join_code.image.clone(), |panel, image| panel.child(
                div().w_full().flex().flex_col().items_center().gap_2()
                    .child(div().size(px(224.)).bg(palette.qr_surface).relative().overflow_hidden()
                        .debug_selector(|| "settings-join-image".into())
                        .child(div().absolute().inset(px(-1.))
                            .child(img(image).size_full().object_fit(ObjectFit::Contain))))
                    .child(div().text_color(palette.text_secondary).text_size(px(FONT_CAPTION))
                        .child("Отсканируйте системной камерой и подтвердите на телефоне. Содержит сетевой адрес этого компьютера, скроется через 60 секунд."))
            ))
    }
}

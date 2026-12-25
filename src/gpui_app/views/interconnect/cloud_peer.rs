//! 仅在用户操作设备详情时获取可关联的同账号云设备。候选名称只用于展示，提交时携带范围和目标摘要。

use super::*;
use crate::application_api::{CloudPeerOptions, DeviceInfo, RingPhase};
use crate::gpui_app::store::Confirmable;

#[derive(Default)]
pub(super) struct Selection {
    epoch: u64,
    loading: bool,
    options: Option<CloudPeerOptions>,
}

impl Selection {
    pub(super) fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.options = None;
        self.loading = false;
    }
}

impl InterconnectView {
    fn refresh_cloud_peer(
        &mut self, change: Option<(String, Option<String>)>, cx: &mut Context<Self>,
    ) {
        let Some(target) = self.detail.clone() else { return };
        if self.cloud_peer.loading { return; }
        self.cloud_peer.loading = true;
        let epoch = self.cloud_peer.epoch;
        let client = self.client.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let changed = change.is_some();
            let result = client.device().cloud_peer_options(target.clone(), change).await;
            let _ = this.update(cx, |this, cx| {
                if this.cloud_peer.epoch != epoch || this.detail.as_ref() != Some(&target) { return; }
                this.cloud_peer.loading = false;
                match result {
                    Ok(options) => {
                        if changed {
                            this.show_toast(if options.selected.is_some() { "Облачное устройство привязано" } else { "Привязка снята" }, cx);
                        }
                        this.cloud_peer.options = Some(options);
                    }
                    Err(error) => this.report_error("Чтение или привязка облачного устройства", error, cx),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn cloud_peer_card(
        &self, device: &DeviceInfo, palette: ThemePalette, cx: &Context<Self>,
    ) -> gpui::Div {
        let loading = self.cloud_peer.loading;
        let options = self.cloud_peer.options.as_ref();
        let snapshot = self.snapshot(cx);
        let phase = snapshot.ringfind_operations.iter()
            .find(|op| op.target.eq_ignore_ascii_case(&device.id)).map(|op| op.phase);
        let status = match phase {
            Some(RingPhase::Ringing) => "Устройство звонит",
            Some(RingPhase::Stopped) => "Устройство перестало звонить",
            Some(RingPhase::Failed) => "Команда не выполнена",
            Some(RingPhase::Unknown) => "Результат неизвестен",
            Some(RingPhase::AwaitingConfirmation) => "Отправлено, ожидание подтверждения устройства",
            Some(_) => "Запрос к Xiaomi Cloud",
            None => "После привязки доступен уровень заряда и облачный звонок",
        };
        let title = if loading { "Чтение…" } else if options.is_some() { "Обновить статус" } else { "Управление привязками" };
        let mut card = div().w_full().mb_3().px_4().py_3().rounded_lg().bg(palette.elevated_bg)
            .flex().flex_col().gap_2().text_size(px(FONT_CAPTION)).text_color(palette.text_secondary)
            .child(div().flex().items_center().justify_between().gap_2()
                .child(div().flex().flex_col().gap_1()
                    .child(div().text_color(palette.text_primary).child("Поиск устройств Xiaomi Cloud"))
                    .child(status))
                .child(ui_button("device-cloud-peers", title, ButtonVariant::Subtle, ButtonSize::Sm, palette)
                    .debug_selector(|| "device-cloud-peers".into())
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_cloud_peer(None, cx)))));
        if matches!(phase, Some(RingPhase::Unknown | RingPhase::Failed)) {
            let target = device.id.clone();
            card = card.child(ui_button("cloud-ring-stop", "Попытка остановить звонок",
                ButtonVariant::Subtle, ButtonSize::Sm, palette)
                .debug_selector(|| "cloud-ring-stop".into())
                .on_click(cx.listener(move |view, _, _, cx| {
                    let client = view.client.clone();
                    let target = target.clone();
                    cx.spawn(async move |this, cx| {
                        let result = client.ring().stop(target).await;
                        let _ = this.update(cx, |view, cx| match result {
                            Ok(()) => view.show_toast("Остановить звонок запрошено, ожидание подтверждения", cx),
                            Err(error) => view.report_error("Остановить звонок", error, cx),
                        });
                    }).detach();
                })));
        }
        if let Some(options) = options {
            let matched = options.devices.iter().any(|device| Some(&device.key) == options.selected.as_ref());
            if options.devices.is_empty() && options.selected.is_none() {
                card = card.child("Нет доступных устройств — убедитесь, что на телефоне включён поиск устройств, и обновите");
            }
            let rows = options.devices.iter().enumerate().map(|(index, item)| {
                let selected = Some(&item.key) == options.selected.as_ref();
                let key = format!("cloud-binding-{}-{}", options.scope, item.key);
                let confirm = self.confirm.as_deref() == Some(key.as_str());
                let label = match (selected, confirm) {
                    (true, true) => "Подтвердить отвязку",
                    (true, false) => "Отвязать",
                    (false, true) => "Подтвердить привязку",
                    (false, false) => "Привязать",
                };
                let change = (options.scope.clone(), (!selected).then(|| item.key.clone()));
                let description = if item.can_ring { item.label.clone() } else { format!("{} · поиск звонка не поддерживается", item.label) };
                div().w_full().flex().items_center().justify_between().gap_2()
                    .child(div().flex_1().truncate().text_color(if selected { palette.accent } else { palette.text_primary })
                        .child(description))
                    .child(ui_button(("cloud-binding", index), label, ButtonVariant::AccentTint, ButtonSize::Sm, palette)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !loading && this.request_confirm(key.clone(), cx) {
                                this.refresh_cloud_peer(Some(change.clone()), cx);
                            }
                        })))
            });
            card = card.children(rows);
            if !matched && options.selected.is_some() {
                let scope = options.scope.clone();
                card = card.child(ui_button("forget-cloud-target", "Отвязать недействительную привязку",
                    ButtonVariant::Subtle, ButtonSize::Sm, palette)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.refresh_cloud_peer(Some((scope.clone(), None)), cx);
                    })));
            }
        }
        card
    }
}

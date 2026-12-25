//! `通用`分页：开机自启动、外观主题、桌面提醒与剪贴板历史保留策略。

use crate::gpui_app::components::tokens::{FONT_BODY_LG, FONT_BODY_SM, RADIUS_CARD_SM};
use gpui::{
    deferred, div, prelude::*, px, svg, Context, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled,
};

use super::{layout::card, ControlCenterModal};
use crate::application_api::RETENTION_OPTIONS;
use crate::gpui_app::components::{
    render_compact_popover_menu_row, ui_popover_surface, ui_section_label, ui_segmented_control,
    ui_switch_row, SegmentedOption, SegmentedSize,
};
use crate::gpui_app::theme::{self, ThemeMode, ThemePalette};

impl ControlCenterModal {
    pub(super) fn render_control_tab_general(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                card(palette)
                    .child(Self::theme_row(palette, cx))
                    .child(ui_switch_row(
                        "ctrl-autostart-switch",
                        "Автозапуск при входе системы",
                        None,
                        self.snapshot(cx).autostart_enabled,
                        true,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            let next = !this.snapshot(cx).autostart_enabled;
                            this.update_setting(
                                |snapshot| snapshot.autostart_enabled = next,
                                move |client| async move {
                                    client.settings().set_autostart(next).await
                                },
                                None,
                                "Не удалось настроить автозапуск",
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
                    .child(ui_section_label("Настольные напоминания", palette))
                    .child(
                        card(palette)
                            .child(ui_switch_row(
                                "ctrl-notify-switch",
                                "Системные уведомления рабочего стола",
                                None,
                                self.snapshot(cx).notifications_enabled,
                                false,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    let next = !this.snapshot(cx).notifications_enabled;
                                    this.update_setting(
                                        |snapshot| snapshot.notifications_enabled = next,
                                        move |client| async move {
                                            client.settings().set_notifications(next).await
                                        },
                                        None,
                                        "Не удалось сохранить настройки уведомлений",
                                        cx,
                                    );
                                }),
                            ))
                            .child(ui_switch_row(
                                "ctrl-flash-switch",
                                "Мерцание значка в строке состояния",
                                None,
                                self.snapshot(cx).tray_flash_enabled,
                                true,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    let next = !this.snapshot(cx).tray_flash_enabled;
                                    this.update_setting(
                                        |snapshot| snapshot.tray_flash_enabled = next,
                                        move |client| async move {
                                            client.settings().set_tray_flash(next).await
                                        },
                                        None,
                                        "Не удалось сохранить настройки мерцания значков",
                                        cx,
                                    );
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(ui_section_label("История буфера обмена", palette))
                    .child(
                        card(palette)
                            .child(ui_switch_row(
                                "ctrl-persist-switch",
                                "Сохранять историю буфера",
                                None,
                                self.snapshot(cx).history_persistence_enabled,
                                false,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    let next = !this.snapshot(cx).history_persistence_enabled;
                                    if !next {
                                        this.ttl_dropdown_open = false;
                                    }
                                    this.update_setting(
                                        |snapshot| snapshot.history_persistence_enabled = next,
                                        move |client| async move {
                                            client.settings().set_history_persistence(next).await
                                        },
                                        None,
                                        "Не удалось сохранить переключатель истории",
                                        cx,
                                    );
                                }),
                            ))
                            .child(self.render_ttl_dropdown_row(palette, cx)),
                    ),
            )
    }

    fn theme_row(palette: ThemePalette, cx: &Context<Self>) -> gpui::Div {
        let current = theme::current_theme_mode();
        let options = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark]
            .into_iter()
            .enumerate()
            .map(|(idx, mode)| SegmentedOption {
                id: ("ctrl-theme-seg", idx).into(),
                label: mode.label().into(),
                selected: current == mode,
                on_click: Box::new(cx.listener(move |_, _, _, cx| {
                    if theme::current_theme_mode() != mode {
                        theme::set_current_theme_mode(mode);
                        cx.refresh_windows();
                        cx.notify();
                    }
                })),
            })
            .collect();
        div()
            .w_full()
            .h(px(52.))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(palette.surface_hover)
            .child(
                div()
                    .text_size(px(FONT_BODY_LG))
                    .text_color(palette.text_primary)
                    .child("Внешний вид"),
            )
            .child(
                ui_segmented_control(SegmentedSize::Md, false, palette, options)
                    .debug_selector(|| "settings-theme".into())
                    .bg(palette.subtle_btn_hover),
            )
    }

    fn render_ttl_dropdown_row(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let enabled = self.snapshot(cx).history_persistence_enabled;
        let open = enabled && self.ttl_dropdown_open;
        let current_secs = self.snapshot(cx).history_ttl_seconds;
        let current_label = RETENTION_OPTIONS
            .iter()
            .find(|(s, _)| *s == current_secs)
            .map(|(_, l)| *l)
            .unwrap_or("12 часов");

        div()
            .w_full()
            .h(px(48.0))
            .when(!enabled, |el| el.opacity(0.45))
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .text_size(px(FONT_BODY_LG))
                    .text_color(palette.text_primary)
                    .child("Срок хранения"),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("ctrl-ttl-select-btn")
                            .debug_selector(|| "settings-retention".into())
                            .h(px(30.0))
                            .px_2()
                            .rounded(px(crate::gpui_app::components::RADIUS_CONTROL))
                            .when(open, |el| el.bg(palette.surface_hover))
                            .when(enabled, |el| {
                                el.cursor_pointer()
                                    .hover(move |s| s.bg(palette.surface_hover))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.ttl_dropdown_open = !this.ttl_dropdown_open;
                                        cx.notify();
                                    }))
                            })
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(px(FONT_BODY_SM))
                                    .text_color(palette.text_secondary)
                                    .child(current_label),
                            )
                            .child(
                                svg()
                                    .path(if open {
                                        "icons/chevron_up.svg"
                                    } else {
                                        "icons/chevron_down.svg"
                                    })
                                    .size(px(13.0))
                                    .text_color(palette.text_secondary),
                            ),
                    )
                    .when(open, |el| {
                        el.child(
                            deferred(
                                ui_popover_surface("ctrl-ttl-dropdown-menu", palette)
                                    .debug_selector(|| "settings-retention-menu".into())
                                    .absolute()
                                    // 保留时长位于最后一行，向上展开以避开窗口底边。
                                    .bottom(px(36.0))
                                    .right_0()
                                    .w(px(138.0))
                                    .p_1()
                                    .rounded(px(RADIUS_CARD_SM))
                                    .gap_0p5()
                                    .children(RETENTION_OPTIONS.iter().enumerate().map(
                                        |(idx, (secs, label))| {
                                            let target_secs = *secs;
                                            render_compact_popover_menu_row(
                                                ("ttl-dropdown-opt", idx),
                                                label,
                                                current_secs == *secs,
                                                palette,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.ttl_dropdown_open = false;
                                                    this.update_setting(
                                                        |snapshot| {
                                                            snapshot.history_ttl_seconds =
                                                                target_secs
                                                        },
                                                        move |client| async move {
                                                            client
                                                                .settings()
                                                                .set_history_ttl(target_secs)
                                                                .await
                                                        },
                                                        None,
                                                        "Не удалось задать срок хранения",
                                                        cx,
                                                    );
                                                }),
                                            )
                                        },
                                    )),
                            )
                            .with_priority(1),
                        )
                    }),
            )
    }
}

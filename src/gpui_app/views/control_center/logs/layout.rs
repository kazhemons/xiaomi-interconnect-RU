//! 顶部保留状态返回与导出操作。筛选项在工具栏下展开，避免遮挡设置弹窗的焦点与退出按钮。
use super::super::WorkspacePage;
use super::{presentation::Line, Action, ControlCenterModal, LogLevel, LogRole, Picker};
use crate::gpui_app::{
    components::{
        reset_scroll,
        tokens::{FONT_BODY_COMPACT, FONT_CAPTION, RADIUS_MD},
        ui_button, ui_search_box, ButtonSize, ButtonVariant,
    },
    theme::ThemePalette,
};
use gpui::{div, prelude::*, px, Context, Div, FontWeight};

const PAGE: usize = 25;
const BUSINESSES: &[&str] = &[
    "Все",
    "Устройство",
    "Bluetooth",
    "P2P",
    "SDK",
    "Аккаунт",
    "Буфер обмена",
    "MiShare",
    "Трансляция",
    "Файл",
    "Уведомления",
    "Звонок",
    "Точка доступа",
    "Xiaomi Cloud",
    "Система",
];
const ROLES: [Option<LogRole>; 5] = [
    None,
    Some(LogRole::App),
    Some(LogRole::Ui),
    Some(LogRole::Confirm),
    Some(LogRole::Mirror),
];
const COPIES: [u8; 7] = [1, 2, 3, 4, 5, 6, 7];

fn row() -> Div {
    div().w_full().flex().items_center().gap_1p5()
}

fn action(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    variant: ButtonVariant,
    p: ThemePalette,
) -> gpui::Stateful<Div> {
    ui_button(id, label, variant, ButtonSize::Sm, p).debug_selector(|| id.into())
}

impl ControlCenterModal {
    pub(in super::super) fn logs_header(&self, p: ThemePalette, cx: &Context<Self>) -> Div {
        let open = self.logs.open;
        div()
            .flex()
            .flex_wrap()
            .min_w_0()
            .gap_1()
            .items_center()
            .when(!open, |bar| bar.child(self.copy_all_button(p, cx)))
            .child(
                action(
                    "diag-logs",
                    if open { "Состояние беспроводной сети" } else { "Журнал работы" },
                    ButtonVariant::Subtle,
                    p,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_logs(cx);
                    window.focus(&this.focus_handle, cx);
                })),
            )
            .child(
                action(
                    "diag-export",
                    if self.logs.exporting {
                        "Экспорт…"
                    } else {
                        "Экспортировать диагностический пакет"
                    },
                    ButtonVariant::AccentTint,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.export_logs(cx))),
            )
    }

    fn picker_button(
        &self,
        picker: Picker,
        id: &'static str,
        label: String,
        p: ThemePalette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let active = self.logs.picker == Some(picker);
        action(
            id,
            label,
            if active {
                ButtonVariant::AccentTint
            } else {
                ButtonVariant::Subtle
            },
            p,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.clear_confirmation(cx);
            this.logs.picker = (!active).then_some(picker);
            cx.notify();
        }))
    }

    fn options(&self, picker: Picker, p: ThemePalette, cx: &Context<Self>) -> Div {
        let logs = &self.logs;
        let options: Vec<(String, bool)> = match picker {
            Picker::Role => ROLES
                .iter()
                .map(|&role| {
                    (
                        role.map_or("Все", LogRole::label).into(),
                        logs.role == role,
                    )
                })
                .collect(),
            Picker::Business => BUSINESSES
                .iter()
                .map(|&label| (label.into(), logs.business.unwrap_or("Все") == label))
                .collect(),
            Picker::Severity | Picker::Logging => LogLevel::ALL
                .iter()
                .map(|&level| {
                    let (text, selected) = if picker == Picker::Severity {
                        (
                            if level == LogLevel::Auto {
                                "Все"
                            } else {
                                level.label()
                            },
                            logs.severity,
                        )
                    } else {
                        (level.label(), logs.report.settings.level)
                    };
                    (text.into(), selected == level)
                })
                .collect(),
            Picker::Retention => COPIES
                .iter()
                .map(|&n| (format!("{n} шт."), n == logs.report.settings.backups))
                .collect(),
        };
        let mut panel = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(px(RADIUS_MD))
            .p_2()
            .bg(p.surface_subtle)
            .text_size(px(FONT_CAPTION))
            .text_color(p.text_secondary);
        let note = match picker {
            Picker::Logging => Some("Уровень логирования применяется ко всем процессам. «Авто» использует RUST_LOG, по умолчанию INFO."),
            Picker::Retention => Some("Ротация при 32 МиБ на файл. Уменьшение числа копий удаляет старые резервы."),
            _ => None,
        };
        if let Some(note) = note {
            panel = panel.child(note);
        }
        panel.child(
            row()
                .flex_wrap()
                .children(
                    options
                        .into_iter()
                        .enumerate()
                        .map(|(index, (label, selected))| {
                            ui_button(
                                ("log-option", index),
                                label,
                                if selected {
                                    ButtonVariant::AccentTint
                                } else {
                                    ButtonVariant::Ghost
                                },
                                ButtonSize::Sm,
                                p,
                            )
                            .debug_selector(move || format!("log-option-{index}").into())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let mut settings = this.logs.report.settings;
                                    this.logs.picker = None;
                                    this.logs.expanded = None;
                                    this.logs.page = 0;
                                    match picker {
                                        Picker::Role => this.logs.role = ROLES[index],
                                        Picker::Business => {
                                            this.logs.business =
                                                (index != 0).then_some(BUSINESSES[index])
                                        }
                                        Picker::Severity => {
                                            this.logs.severity = LogLevel::ALL[index]
                                        }
                                        Picker::Logging => {
                                            settings.level = LogLevel::ALL[index];
                                            this.change_logs(Action::Save(settings), cx);
                                        }
                                        Picker::Retention => {
                                            settings.backups = COPIES[index];
                                            this.change_logs(Action::Save(settings), cx);
                                        }
                                    }
                                    cx.notify();
                                },
                            ))
                        }),
                ),
        )
    }

    pub(in super::super) fn render_logs(&self, p: ThemePalette, cx: &Context<Self>) -> Div {
        let logs = &self.logs;
        let lines = logs.matching(&logs.search.read(cx).text());
        let settings = logs.report.settings;
        let confirming = self.confirm.is_confirming("clear-logs");
        let severity = if logs.severity == LogLevel::Auto {
            "Все"
        } else {
            logs.severity.label()
        };
        let count = lines.len();
        let pages = count.div_ceil(PAGE).max(1);
        let page = logs.page.min(pages - 1);
        let mut panel = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .text_color(p.text_secondary)
            .text_size(px(FONT_CAPTION))
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(ui_search_box(&logs.search, p, cx)),
                    )
                    .child(
                        action(
                            "logs-pause",
                            if logs.paused { "Продолжить" } else { "Пауза" },
                            ButtonVariant::Subtle,
                            p,
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| this.pause_logs(!this.logs.paused, cx)),
                        ),
                    ),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(self.picker_button(
                        Picker::Business,
                        "logs-business",
                        format!("Сервис · {}", logs.business.unwrap_or("Все")),
                        p,
                        cx,
                    ))
                    .child(self.picker_button(
                        Picker::Role,
                        "logs-role",
                        format!("Процесс · {}", logs.role.map_or("Все", LogRole::label)),
                        p,
                        cx,
                    ))
                    .child(self.picker_button(
                        Picker::Severity,
                        "logs-level",
                        format!("Уровень · {severity}"),
                        p,
                        cx,
                    )),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(self.picker_button(
                        Picker::Logging,
                        "logs-writing",
                        format!("Запись · {}", settings.level.label()),
                        p,
                        cx,
                    ))
                    .child(self.picker_button(
                        Picker::Retention,
                        "logs-copies",
                        format!("Резерв · {} шт.", settings.backups),
                        p,
                        cx,
                    ))
                    .child(div().flex_1())
                    .child(
                        action(
                            "logs-clear",
                            if confirming {
                                "Подтвердить очистку"
                            } else {
                                "Очистить логи"
                            },
                            ButtonVariant::DangerTint,
                            p,
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| this.change_logs(Action::Clear, cx)),
                        ),
                    ),
            );
        if let Some(picker) = logs.picker {
            panel = panel.child(self.options(picker, p, cx));
        }
        if logs.report.config_invalid {
            panel = panel.child(
                div()
                    .text_color(p.danger)
                    .child("Некорректная конфигурация лога — выберите уровень записи и число резервных копий заново."),
            );
        }
        if confirming {
            panel = panel.child(
                div()
                    .text_color(p.danger)
                    .child("Очистить текущие логи, crash-записи и ротационные резервы всех процессов?"),
            );
        }
        let info = format!("{:.1} MiB", logs.report.bytes as f64 / 1048576.);
        panel = panel.child(
            row()
                .px_1()
                .child(
                    div()
                        .flex_1()
                        .text_color(if logs.failed { p.danger } else { p.text_muted })
                        .child(logs.stats(&lines)),
                )
                .child(info),
        );
        if logs.report.skipped > 0 || logs.report.truncated {
            let mut hint = String::new();
            if logs.report.truncated {
                hint.push_str("Показаны только недавние записи; экспорт включает все проверяемые логи.");
            }
            if logs.report.skipped > 0 {
                hint.push_str(&format!(
                    "Пропущено {} старых или недействительных записей.",
                    logs.report.skipped
                ));
            }
            panel = panel.child(div().text_color(p.text_muted).child(hint));
        }
        if count == 0 && !logs.loading && !logs.failed {
            panel = panel.child(div().py_5().text_center().child(if logs.lines.is_empty() {
                "Логов пока нет"
            } else {
                "Нет логов по фильтру"
            }));
        } else {
            panel = panel.child(
                div().flex().flex_col().gap_1().children(
                    lines
                        .into_iter()
                        .skip(page * PAGE)
                        .take(PAGE)
                        .enumerate()
                        .map(|(i, line)| self.log_row(i, line, p, cx)),
                ),
            );
        }
        if pages > 1 {
            panel = panel.child(
                row()
                    .justify_center()
                    .when(page > 0, |bar| {
                        bar.child(
                            action("logs-prev", "Предыдущая страница", ButtonVariant::Subtle, p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.logs.page = page - 1;
                                    reset_scroll("control-center-scroll");
                                    cx.notify();
                                }),
                            ),
                        )
                    })
                    .child(format!("{} / {pages}", page + 1))
                    .when(page + 1 < pages, |bar| {
                        bar.child(
                            action("logs-next", "Следующая страница", ButtonVariant::Subtle, p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.pause_logs(true, cx);
                                    this.logs.page = page + 1;
                                    reset_scroll("control-center-scroll");
                                }),
                            ),
                        )
                    }),
            );
        }
        panel
    }

    fn log_row(
        &self,
        index: usize,
        line: &Line,
        p: ThemePalette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let color = match line.level {
            LogLevel::Error => p.danger,
            LogLevel::Warn => p.warning,
            LogLevel::Info => p.accent,
            _ => p.text_muted,
        };
        let full = line.full.clone();
        let expanded = self.logs.expanded.as_ref() == Some(&full);
        let trace_id = line.trace_id;
        let selection = full.clone();
        div()
            .id(("log-row", index))
            .rounded(px(RADIUS_MD))
            .w_full()
            .p_2()
            .debug_selector(move || format!("log-row-{index}").into())
            .bg(p.elevated_bg)
            .hover(move |style| style.bg(p.surface_hover))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap_0p5()
            .child(
                row()
                    .child(
                        div()
                            .text_color(color)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(line.level.label()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(p.text_muted)
                            .child(line.detail.clone()),
                    )
                    .when_some(trace_id, |bar, id| {
                        bar.child(
                            div()
                                .id(("logs-trace", index))
                                .text_color(p.accent)
                                .child("Трассировка")
                                .debug_selector(move || format!("logs-trace-{index}").into())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.logs.business = None;
                                    this.logs.role = None;
                                    this.logs.severity = LogLevel::Auto;
                                    this.logs.search.update(cx, |input, cx| {
                                        input.set_text(format!("{id:032x}"), cx)
                                    });
                                    reset_scroll("control-center-scroll");
                                })),
                        )
                    })
                    .child(
                        div()
                            .id(("logs-copy", index))
                            .text_color(p.accent)
                            .child("Копировать")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.services.copy_text_with_toast(
                                    full.clone(),
                                    "Детали лога скопированы",
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .overflow_hidden()
                    .text_color(p.text_primary)
                    .text_size(px(FONT_BODY_COMPACT))
                    .child(if expanded {
                        line.full.clone()
                    } else {
                        line.title.clone()
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.logs.expanded = (!expanded).then(|| selection.clone());
                cx.notify();
            }))
    }
}

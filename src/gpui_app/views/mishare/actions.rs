//! 互传页的文件选择与任务操作。任务回调绑定传输 ID，筛选或重排后仍指向原文件。

use super::MiShareView;
use crate::application_api::{events::Domain, SystemApi};
use crate::gpui_app::store::Confirmable;
use gpui::{Context, PathPromptOptions};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) enum TransferAction {
    Cancel(String),
    Remove(String),
    ClearHistory,
}

impl MiShareView {
    /// 暂存来自访达右键等外部入口的文件列表，并自动展开设备列表等待用户点选目标。
    pub(crate) fn stage_external_send_files(
        &mut self,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let mut seen = HashSet::new();
        let mut valid_files = Vec::new();
        let mut dir_count = 0usize;

        for path in paths {
            if !seen.insert(path.clone()) {
                continue;
            }
            if path.is_file() {
                valid_files.push(path);
            } else if path.is_dir() {
                dir_count += 1;
            }
        }

        if valid_files.is_empty() {
            self.pending_send_files.clear();
            let message = if dir_count > 0 {
                "MiShare пока не поддерживает отправку папок — выберите файлы"
            } else {
                "Нет локальных файлов для отправки"
            };
            self.show_toast(message, cx);
            cx.notify();
            return;
        }

        let file_count = valid_files.len();
        self.pending_send_files = valid_files;
        self.list.top();
        self.set_expanded(true, cx);
        if dir_count > 0 {
            self.show_toast(
                format!("Папки ({dir_count}) пропущены — выберите устройство-получатель и отправьте остальные {file_count} файлов"),
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn clear_pending_send_files(&mut self, cx: &mut Context<Self>) {
        if !self.pending_send_files.is_empty() {
            self.pending_send_files.clear();
            cx.notify();
        }
    }

    pub(crate) fn pick_and_send_files(
        &mut self,
        target_override: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.busy_message(cx).is_some() {
            self.show_toast("Отправка MiShare, подождите", cx);
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        if target_override.is_some() {
            self.selected_mishare_device_id = target_override;
        }
        let target = self.selected_mishare_device_id.clone();
        let generation = self.last_account_generation;
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    if generation == this.last_account_generation {
                        this.send_files_to_target(paths, target, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn send_files_to_target(
        &mut self,
        paths: Vec<PathBuf>,
        target: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        if self.busy_message(cx).is_some() {
            self.show_toast("Отправка MiShare, подождите", cx);
            return;
        }
        let target = target
            .or_else(|| self.selected_mishare_device_id.clone())
            .or_else(|| super::default_mishare_device_id(&self.snapshot(cx).devices));
        self.mishare_sending_target = target.clone();
        self.set_busy_message(Some(format!("Отправка {} файлов…", paths.len())), cx);
        cx.notify();
        let client = self.client.clone();
        let generation = self.last_account_generation;
        cx.spawn(async move |this, cx| {
            let result = client.transfer().send_files(target, paths).await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.last_account_generation {
                    return;
                }
                this.mishare_sending_target = None;
                this.set_busy_message(None, cx);
                match result {
                    Ok(batch) => {
                        this.list.top();
                        this.show_toast(format!("Отправлено {} файлов", batch.ids.len()), cx);
                    }
                    Err(error) => this.report_error("Отправить файл", error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_path(&self, path: &Path, label: &str, cx: &mut Context<Self>) {
        if let Err(err) = SystemApi::open_local_path(path) {
            self.show_toast(format!("Не удалось открыть {label}: {err}"), cx);
        }
    }

    pub(super) fn run_action(&mut self, action: TransferAction, cx: &mut Context<Self>) {
        use TransferAction::*;
        if matches!(action, ClearHistory) && !self.request_confirm("clear_mishare", cx) {
            return;
        }
        self.update_snapshot(Domain::Transfer, cx, |snapshot| {
            snapshot.transfers.retain(|item| match &action {
                ClearHistory => !item.is_complete && !item.failed,
                Cancel(id) | Remove(id) => item.transfer_id != *id,
            });
        });
        cx.notify();
        let command = self.begin_snapshot_command(Domain::Transfer, cx);
        let client = self.client.clone();
        let generation = self.last_account_generation;
        cx.spawn(async move |this, cx| {
            let api = client.transfer();
            let (label, result) = match action {
                ClearHistory => ("Очистить историю MiShare", api.clear().await),
                Cancel(id) => ("Отменить задачу MiShare", api.cancel(id).await),
                Remove(id) => ("Удалить запись MiShare", api.remove(id).await),
            };
            drop(command);
            let _ = this.update(cx, |this, cx| {
                if generation != this.last_account_generation {
                    return;
                }
                match result {
                    Ok(()) => this.show_toast(format!("{label} выполнено"), cx),
                    Err(err) => {
                        this.refresh_now(Domain::Transfer, cx);
                        this.show_toast(format!("Ошибка {label}: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

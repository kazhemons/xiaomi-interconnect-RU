//! 云待办增删改动作。

use super::CloudTodosView;
use crate::application_api::CloudTodoView;
use gpui::Context;

impl CloudTodosView {
    pub(crate) fn select_cloud_todo(
        &mut self,
        item: Option<CloudTodoView>,
        cx: &mut Context<Self>,
    ) {
        self.confirm.clear();
        if let Some(todo) = item {
            self.selected_todo_id = Some(todo.sync_id);
            let title = todo.title;
            self.todo_edit_input
                .update(cx, |i, cx| i.set_text(title, cx));
        } else {
            self.selected_todo_id = None;
            self.todo_edit_input.update(cx, |i, cx| i.clear(cx));
        }
        cx.notify();
    }

    pub(crate) fn save_selected_cloud_todo(&mut self, cx: &mut Context<Self>) {
        let Some(ref sid) = self.selected_todo_id else {
            return;
        };
        let Some(existing) = self
            .cloud_snapshot(cx)
            .todos
            .iter()
            .find(|t| &t.sync_id == sid)
            .cloned()
        else {
            return;
        };
        let new_title = self.todo_edit_input.read(cx).text().trim().to_owned();
        if new_title.is_empty() {
            self.show_toast("Содержание задачи не может быть пустым", cx);
            return;
        }
        if new_title == existing.title {
            self.show_toast("Содержание задачи не изменилось", cx);
            return;
        }
        let is_finish = existing.is_finish;
        let client = self.cloud_session(cx);
        let session = client.clone();
        cx.spawn(async move |this, cx| {
            let res = client.update_todo(existing, new_title, is_finish).await;
            let _ = this.update(cx, |this, cx| {
                if !session.is_current() {
                    return;
                }
                match res {
                    Ok(updated) => {
                        this.update_cloud(cx, false, |snapshot| {
                            if let Some(slot) = snapshot
                                .todos
                                .iter_mut()
                                .find(|t| t.sync_id == updated.sync_id)
                            {
                                *slot = updated;
                            }
                        });
                        this.persist_cloud(cx);
                        this.show_toast("Изменения задачи сохранены", cx);
                    }
                    Err(err) => {
                        this.show_toast(format!("Не удалось сохранить задачу: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn submit_new_cloud_todo(&mut self, cx: &mut Context<Self>) {
        let title = self.todo_new_input.read(cx).text().trim().to_owned();
        if title.is_empty() {
            self.show_toast("Введите содержимое задачи", cx);
            return;
        }
        let client = self.cloud_session(cx);
        let session = client.clone();
        cx.spawn(async move |this, cx| {
            let res = client.create_todo(title).await;
            let _ = this.update(cx, |this, cx| {
                if !session.is_current() {
                    return;
                }
                match res {
                    Ok(todo) => {
                        this.todo_new_input.update(cx, |i, cx| i.clear(cx));
                        let clone_for_select = todo.clone();
                        this.update_cloud(cx, false, |snapshot| {
                            snapshot.todos.insert(0, todo);
                        });
                        this.select_cloud_todo(Some(clone_for_select), cx);
                        this.persist_cloud(cx);
                        this.show_toast("Облачная задача добавлена", cx);
                    }
                    Err(err) => {
                        this.show_toast(format!("Не удалось добавить облачную задачу: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_cloud_todo(&mut self, item: CloudTodoView, cx: &mut Context<Self>) {
        let next_finish = !item.is_finish;
        let title = item.title.clone();
        let client = self.cloud_session(cx);
        let session = client.clone();
        cx.spawn(async move |this, cx| {
            let res = client.update_todo(item, title, next_finish).await;
            let _ = this.update(cx, |this, cx| {
                if !session.is_current() {
                    return;
                }
                match res {
                    Ok(updated) => {
                        this.update_cloud(cx, false, |snapshot| {
                            if let Some(slot) = snapshot
                                .todos
                                .iter_mut()
                                .find(|t| t.sync_id == updated.sync_id)
                            {
                                *slot = updated;
                            }
                        });
                        this.persist_cloud(cx);
                    }
                    Err(err) => {
                        this.show_toast(format!("Не удалось обновить статус задачи: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn delete_cloud_todo(
        &mut self,
        sync_id: String,
        e_tag: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.cloud_session(cx);
        let session = client.clone();
        let sid_clone = sync_id.clone();
        cx.spawn(async move |this, cx| {
            let res = client.delete_todo(sid_clone, e_tag).await;
            let _ = this.update(cx, |this, cx| {
                if !session.is_current() {
                    return;
                }
                match res {
                    Ok(()) => {
                        this.update_cloud(cx, false, |snapshot| {
                            snapshot.todos.retain(|t| t.sync_id != sync_id);
                        });
                        if this.selected_todo_id.as_deref() == Some(sync_id.as_str()) {
                            this.select_cloud_todo(None, cx);
                        }
                        this.persist_cloud(cx);
                        this.show_toast("Задача удалена", cx);
                    }
                    Err(err) => {
                        this.show_toast(format!("Не удалось удалить задачу: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

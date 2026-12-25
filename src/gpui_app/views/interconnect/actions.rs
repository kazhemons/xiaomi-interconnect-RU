//! 设备互联动作、设备状态刷新与响铃/投屏/热点状态的更新。

use super::*;
use crate::application_api::{events::Domain, SessionId};

impl InterconnectView {
    pub(crate) fn toggle_device_ring(
        &mut self,
        device_id: String,
        device_name: String,
        cx: &mut Context<Self>,
    ) {
        let is_ringing_this = self
            .snapshot(cx)
            .ringfind_operations
            .iter()
            .any(|operation| {
                operation.target.eq_ignore_ascii_case(&device_id) && operation.wants_ringing()
            });
        let next_ring = !is_ringing_this;
        cx.notify();
        let client = self.client.clone();
        let dev_name_toast = device_name.clone();
        cx.spawn(async move |this, cx| {
            let result = if next_ring {
                client.ring().start(device_id, device_name).await
            } else {
                client.ring().stop(device_id).await
            };
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.report_error("Операции звонка", error, cx);
                } else {
                    this.show_toast(
                        if next_ring {
                            format!("Звонок-поиск отправлен на «{dev_name_toast}» (ещё раз — чтобы остановить)")
                        } else {
                            format!("Остановить звонок-поиск на «{dev_name_toast}» запрошено, ожидание подтверждения")
                        },
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 判断指定设备是否存在可停止的投屏操作。
    pub(crate) fn is_device_mirroring(
        &self,
        device_id: &str,
        ip_addresses: &[String],
        cx: &App,
    ) -> bool {
        self.snapshot(cx)
            .is_device_mirroring(device_id, ip_addresses)
    }

    pub(crate) fn toggle_device_mirror(
        &mut self,
        device_id: String,
        device_name: String,
        peer_ip: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let ip_slice: Vec<String> = peer_ip.iter().cloned().collect();
        let is_mirroring_this = self.is_device_mirroring(&device_id, &ip_slice, cx);
        let next_mirror = !is_mirroring_this;
        let client = self.client.clone();
        let dev_name_toast = device_name;
        cx.spawn(async move |this, cx| {
            let res = if next_mirror {
                client.mirror().open_screen(device_id, peer_ip).await
            } else {
                client.mirror().stop_device(device_id, peer_ip).await
            };
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(()) => {
                        this.show_toast(
                            if next_mirror {
                                format!("Запрошена трансляция экрана на «{dev_name_toast}»")
                            } else {
                                format!("Остановить трансляцию на «{dev_name_toast}» запрошено")
                            },
                            cx,
                        );
                    }
                    Err(err) => {
                        this.report_error("Операции трансляции", err, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn close_mirror_session(&mut self, id: SessionId, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            if let Err(error) = client.mirror().close_session(id).await {
                let _ = this.update(cx, |this, cx| this.report_error("Закрыть окно трансляции", error, cx));
            }
        })
        .detach();
    }

    pub(crate) fn send_mirror_nav_command(
        &mut self,
        id: SessionId,
        command: crate::application_api::MirrorNavigation,
        label: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let res = client.mirror().navigate(id, command).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(err) = res {
                    this.report_error(&format!("Отправить команду «{label}»"), err, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn request_mirror_keyframe(&mut self, id: SessionId, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client.mirror().request_idr(id).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => this.show_toast("Обновление изображения этого окна запрошено", cx),
                    Err(err) => this.report_error("Запрос ключевых кадров", err, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_mirror_audio_routing(
        &mut self,
        id: SessionId,
        next: bool,
        cx: &mut Context<Self>,
    ) {
        self.update_snapshot(Domain::Mirror, cx, |snapshot| {
            if let Some(session) = snapshot.mirror_sessions.iter_mut().find(|s| s.id == id) {
                session.audio_enabled = next;
            }
        });
        cx.notify();

        let client = self.client.clone();
        let command = self.begin_snapshot_command(Domain::Mirror, cx);
        cx.spawn(async move |this, cx| {
            let res = client.mirror().set_audio_routing(id, next).await;
            drop(command);
            let _ = this.update(cx, |this, cx| {
                if let Err(err) = res {
                    this.report_error("Переключить звук окна", err, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 切换指定设备的手机个人热点开关（`hotspot.start` / `hotspot.stop`）。
    /// 界面状态完全派生自后端权威 `HotspotDeviceView`，不维护前端乐观镜像。
    pub(crate) fn toggle_device_hotspot(
        &mut self,
        device_id: String,
        device_name: String,
        cx: &mut Context<Self>,
    ) {
        let currently_active = self
            .snapshot(cx)
            .hotspot_for_device(&device_id)
            .is_some_and(|h| h.is_active_or_opening());
        let next_open = !currently_active;
        let client = self.client.clone();
        let dev_name_toast = device_name;
        cx.spawn(async move |this, cx| {
            let res = client.hotspot().set_enabled(device_id, next_open).await;
            let _ = this.update(cx, |this, cx| {
                this.runtime.update(cx, |store, _| {
                    store.refresh(crate::application_api::events::Domain::Hotspot);
                });
                match res {
                    Ok(()) => {
                        this.show_toast(
                            if next_open {
                                format!("У «{dev_name_toast}» запрошено включение точки доступа")
                            } else {
                                format!("У «{dev_name_toast}» запрошено выключение точки доступа")
                            },
                            cx,
                        );
                    }
                    Err(err) => {
                        this.report_error("Операции с точкой доступа телефона", err, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 手动请求本机连接指定设备已开启的手机个人热点 Wi-Fi。
    pub(crate) fn connect_device_hotspot_wifi(
        &mut self,
        device_id: String,
        device_name: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let res = client.hotspot().connect_wifi(device_id).await;
            let _ = this.update(cx, |this, cx| {
                this.runtime.update(cx, |store, _| {
                    store.refresh(crate::application_api::events::Domain::Hotspot);
                });
                match res {
                    Ok(()) => {
                        this.show_toast(format!("Подключение к Wi-Fi точки доступа «{device_name}»…"), cx);
                    }
                    Err(err) => {
                        this.report_error("Подключить Wi-Fi точки доступа телефона", err, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 请求在桌面独立小窗中打开手机指定应用（`mirror.open_recent_app`）。
    pub(crate) fn launch_recent_app(
        &mut self,
        device_id: String,
        package_name: String,
        app_label: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let res = client.mirror().open_app(device_id, package_name).await;
            let _ = this.update(cx, |this, cx| {
                this.refresh_now(Domain::Mirror, cx);
                match res {
                    Ok(()) => {
                        this.show_toast(format!("Открыть «{app_label}» в отдельном окне запрошено"), cx);
                    }
                    Err(err) => {
                        this.report_error(&format!("Открыть «{app_label}»"), err, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 主动请求发现服务刷新，设备结果通过订阅返回。
    pub(crate) fn request_device_refresh(&mut self, cx: &mut Context<Self>) {
        if self.device_refresh_in_flight {
            return;
        }
        self.device_refresh_in_flight = true;
        self.show_toast("Принудительное обновление статуса устройств…", cx);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let result = client.device().refresh().await;
            let _ = this.update(cx, |this, cx| {
                this.device_refresh_in_flight = false;
                this.refresh_now(Domain::Device, cx);
                match result {
                    Ok(_) => this.show_toast("Обновление статуса устройств запрошено", cx),
                    Err(error) => this.report_error("Принудительное обновление", error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

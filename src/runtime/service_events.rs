//! 显式绑定到单个 [`Runtime`] 实例的服务事件消费与本地投递处理。

use super::clipboard::decode_clipboard_image_path;
use super::clipboard_source::{needs_device_name, ClipboardDeviceNames};
use super::clipboard_delivery::{ApplyPlan, ClipboardDeliveryBook};
use super::clipboard_store::ClipboardSinkState;
use super::Runtime;
use super::XiaomiInboundClipboardEvent;
use super::XiaomiServiceMessage;
use anyhow::Context;
use crate::host::storage::ClipboardRecord;
use sha2::Digest;
use sha2::Sha256;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;


/// 将无敏感数据的机器可读诊断码映射为用户可读提示；
/// 此处刻意采用封闭白名单，避免未知状态码演变为 UI 文案或泄露协议原文。
pub(super) fn xiaomi_diagnostic_message(code: &str) -> &'static str {
    match code {
        "peer_discovered" => "Обнаружено анонимное устройство Xiaomi — проверка условий подключения",
        "kcp_endpoint_missing" => "Устройство не опубликовало доступный LAN KCP-эндпоинт",
        "kcp_connecting" => "Подключение к LAN KCP-эндпоинту устройства…",
        "kcp_connected" => "KCP-транспорт установлен — запрошена физическая синхронизация Xiaomi",
        "kcp_open_failed" | "kcp_receive_failed" => "KCP/UDP недоступен или прерван устройством",
        "physical_sync_accepted" => "Устройство приняло физическую синхронизацию — аутентификация того же аккаунта…",
        "physical_sync_send_failed" => "Не удалось отправить запрос физической синхронизации Xiaomi",
        "physical_sync_protocol_failed" => "Протокол физической синхронизации несовместим или недействителен",
        "physical_sync_rejected" => "Устройство отклонило запрос физической синхронизации",
        "physical_sync_missing_device_info" => "Устройство приняло синхронизацию, но не вернуло необходимую информацию",
        "physical_sync_timeout" => {
            "Устройство не приняло синхронизацию вовремя; убедитесь: обе стороны в одной WLAN, интерконнект включён"
        }
        "physical_keepalive_failed" => "Установленное физическое соединение не удержалось",
        "account_pair_failed" => "Аутентификация DeviceAuth/AccountPair (тот же аккаунт) не завершена",
        "message_center_opening" => "Аутентификация завершена — открытие канала буфера MessageCenter",
        "message_center_open_failed" | "message_center_timeout" => {
            "Канал буфера MessageCenter не установлен или отклонён устройством"
        }
        "device_info_sent" => "Синхронизация информации об устройстве доверия…",
        "device_info_accepted" => "Информация доверия подтверждена — завершение авторизации буфера…",
        "device_info_rejected" | "device_info_timeout" => "Синхронизация информации об устройстве отклонена или без ответа",
        "adv_key_sent" => "Синхронизация LAN-ключа доверия…",
        "adv_key_received" => "LAN-ключ доверия подтверждён, канал буфера доступен",
        "adv_key_rejected" | "adv_key_timeout" => "Синхронизация LAN-ключа доверия отклонена или без ответа",
        "networking_sync_failed" => "Сбой сетевой синхронизации после аутентификации",
        "message_center_ready" => "Канал MessageCenter готов",
        "clipboard_bitmap_unsupported" => {
            "Получен Xiaomi Bitmap MIME (0xEE) — не скачивается как обычный файл"
        }
        "clipboard_mime_unsupported" => "Получен нераспознанный MIME буфера Xiaomi — загрузка не начата",
        "clipboard_file_channel_opening" => "Получен анонс файла — открытие файлового канала устройства",
        "clipboard_file_received" => "Файл устройства полностью получен и записан в буфер",
        "clipboard_file_channel_failed" => "Не удалось подключить или согласовать файловый канал",
        "clipboard_file_info_failed" => "Запрос информации о файле не удался или отклонён",
        "clipboard_file_metadata_failed" => "Метаданные содержимого файла недействительны или не совпадают с анонсом",
        "clipboard_file_stream_failed" => "Сбой передачи фрагментов файла или несовпадение длины",
        "clipboard_file_persist_failed" => "Файл получен, но не удалось записать на компьютер",
        "clipboard_file_receive_failed" => "Файловый канал не установлен или сбой передачи",
        "realtime_route_timeout" => "Канал буфера не был полностью готов вовремя",
        _ => "Неизвестная стадия диагностики безопасности соединения",
    }
}

pub(super) fn bounded_metadata(value: String) -> String {
    value.chars().take(512).collect()
}

/// 无序号的历史查询仅在账本没有近期身份时使用栈顶抑制，不能阻止失败落点恢复。
fn register_xiaomi_clipboard_text_event(
    recent: &mut ClipboardDeliveryBook,
    records: &[ClipboardRecord],
    source_device_id: &str,
    sequence: Option<u8>,
    text: &str,
    now: Instant,
) -> Option<ApplyPlan> {
    let historical_duplicate = sequence.is_none() && records.first().is_some_and(|record| {
        record.is_across_devices
            && record.content == text
            && record
                .source_device_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(source_device_id))
    });
    recent.begin(
        source_device_id,
        sequence,
        Sha256::digest(text.as_bytes()).into(),
        historical_duplicate,
        now,
    )
}

impl Runtime {
    fn record_clipboard_outcome(self: &Arc<Self>, plan: ApplyPlan, system: Option<&anyhow::Result<()>>, history: Option<&anyhow::Result<(ClipboardRecord, bool)>>, path: Option<&Path>) {
        let mut book = self.clipboard.recent_xiaomi_events.lock().unwrap();
        let outcome = match path {
            Some(path) => book.settle_file(plan, system, history, Instant::now(), Some(path)),
            None => book.settle(plan, system, history, Instant::now()),
        };
        drop(book);
        if let Some(Err(error)) = system {
            self.set_last_error(format!("Не удалось записать в системный буфер: {error}"));
        } else if let Some(Err(error)) = history {
            self.set_last_error(format!("Не удалось сохранить историю буфера: {error}"));
        } else if outcome.as_ref().is_some_and(|outcome|
            outcome.system == ClipboardSinkState::Applied && outcome.history != ClipboardSinkState::Failed) {
            *self.last_error.lock().unwrap() = None;
        }
        self.changes.notify(super::Domain::Clipboard);
    }
    pub(super) fn handle_xiaomi_clipboard_event(
        self: &Arc<Self>,
        stop: &interconnect_core::driver_api::StopToken,
        event: XiaomiInboundClipboardEvent,
    ) -> bool {
        // 代次关闭与本地投递串行化；在旧账号真正停止后不能再写系统剪贴板。
        let mut pending = Some(event);
        let delivered = stop.with_running(|| {
            let event = pending.take().expect("Событие буфера обрабатывается один раз");
            if !self.cross_device_flow_enabled() || !self.clipboard_sync_enabled() {
                self.discard_pending_clipboard_file(&event);
                return Ok(false);
            }
            self.deliver_xiaomi_clipboard_event(stop, event);
            Ok(true)
        });
        if let Some(event) = pending {
            self.discard_pending_clipboard_file(&event);
        }
        delivered.unwrap_or(false)
    }

    fn deliver_xiaomi_clipboard_event(
        self: &Arc<Self>,
        stop: &interconnect_core::driver_api::StopToken,
        mut event: XiaomiInboundClipboardEvent,
    ) {
        if needs_device_name(&event.source_device_id, &event.source_device_name) {
            let mut names = ClipboardDeviceNames::new(self);
            if let Some(name) = names.resolve(&event.source_device_id, &event.source_device_name) {
                event.source_device_name = name.to_owned();
            }
        }
        if matches!(event.kind.as_str(), "text" | "file") {
            let Some(ready) = self.queue_screen_locked_clipboard_event(stop, event) else {
                return;
            };
            event = ready;
        }
        match event.kind.as_str() {
            "text" => self.handle_xiaomi_clipboard_text_event(event),
            "file_start" => self.handle_xiaomi_clipboard_file_start_event(event),
            "file" => self.handle_xiaomi_clipboard_file_event(event),
            _ => self.set_last_error("Unsupported Xiaomi clipboard service event"),
        }
    }

    pub(super) fn handle_xiaomi_clipboard_file_start_event(
        self: &Arc<Self>,
        event: XiaomiInboundClipboardEvent,
    ) {
        if !event.mime_type.starts_with("image/")
            || event.file_name.trim().is_empty()
            || event.file_name.len() > 1024
            || event.file_name.as_bytes().contains(&0)
            || event.file_name.chars().any(char::is_control)
        {
            return;
        }

        let file_name = event.file_name.trim().to_owned();
        let source_device_id = bounded_metadata(event.source_device_id);
        let source_device_name = bounded_metadata(event.source_device_name);
        let mut start_key = Sha256::new();
        start_key.update([event.sequence_id]);
        start_key.update(event.mime_type.as_bytes());
        start_key.update([0]);
        start_key.update(file_name.as_bytes());
        if !self.clipboard.recent_xiaomi_events.lock().unwrap().register_announcement(
            &source_device_id,
            Some(event.sequence_id),
            start_key.finalize().into(),
            Instant::now(),
        ) {
            return;
        }
        if self.tray_flash_enabled() {
            self.trigger_tray_flash();
        }
        if self.notifications_enabled() {
            crate::host::notify::media_receiving("图片", &file_name, Some(&source_device_name));
        }
    }

    pub(super) fn handle_xiaomi_clipboard_text_event(
        self: &Arc<Self>,
        event: XiaomiInboundClipboardEvent,
    ) {
        if event.text.is_empty() {
            return;
        }
        if !self.clipboard_sync_enabled() {
            return;
        }
        let records = if event.sequence_known { Vec::new() } else { self.daemon_history_records().unwrap_or_default() };
        let received = Instant::now();
        let Some(plan) = register_xiaomi_clipboard_text_event(
            &mut self.clipboard.recent_xiaomi_events.lock().unwrap(),
            &records,
            &event.source_device_id,
            event.sequence_known.then_some(event.sequence_id),
            &event.text,
            received,
        ) else {
            return;
        };
        let timestamp = if event.created_at_ms > 0 {
            event.created_at_ms
        } else {
            chrono::Utc::now().timestamp_millis()
        };
        let source_device_id = bounded_metadata(event.source_device_id);
        let source_device_name = bounded_metadata(event.source_device_name);
        let source_device_type = bounded_metadata(event.source_device_type);
        let text = event.text;
        let record = ClipboardRecord {
            id: 0,
            content: text.clone(),
            mime_type: "text/plain".into(),
            is_across_devices: true,
            source_device_id: Some(source_device_id),
            source_device_name: Some(source_device_name.clone()),
            source_device_type: Some(source_device_type),
            created_at_ms: timestamp,
            is_favorite: false,
        };

        let (clipboard_result, history_result) = plan.execute(|| {
            self.arm_remote_clipboard_restore_timer(Instant::now());
            self.clipboard.monitor.lock().unwrap()
                .write_and_suppress(&text, std::time::Duration::from_secs(3))
        }, || self.enqueue_record_with_storage(record));
        self.record_clipboard_outcome(plan, clipboard_result.as_ref(), history_result.as_ref(), None);
        if matches!(clipboard_result, Some(Ok(()))) {
            if self.tray_flash_enabled() {
                self.trigger_tray_flash();
            }
            if self.notifications_enabled() {
                crate::host::notify::text_received(&text, Some(&source_device_name));
            }
        }
    }

    pub(super) fn handle_xiaomi_clipboard_file_event(
        self: &Arc<Self>,
        event: XiaomiInboundClipboardEvent,
    ) {
        const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
        let result = (|| -> anyhow::Result<(PathBuf, [u8; 32])> {
            if event.file_name.trim().is_empty()
                || event.file_name.len() > 1024
                || event.file_name.as_bytes().contains(&0)
                || event.file_name.chars().any(char::is_control)
            {
                anyhow::bail!("received Xiaomi clipboard file name is invalid");
            }
            let path = Path::new(&event.path)
                .canonicalize()
                .context("received Xiaomi clipboard file does not exist")?;
            let inbound_dir = self.config.data_dir.join("xiaomi-inbound");
            let _ = std::fs::create_dir_all(&inbound_dir);
            let inbound_root = inbound_dir
                .canonicalize()
                .context("Xiaomi inbound directory is unavailable")?;
            if !path.starts_with(&inbound_root) {
                anyhow::bail!("received Xiaomi clipboard file is outside private storage");
            }
            let metadata = path
                .metadata()
                .context("read received Xiaomi clipboard file metadata")?;
            if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_FILE_BYTES {
                anyhow::bail!("received Xiaomi clipboard file size is invalid");
            }
            let mime_code = crate::services::clipboard::topic_payload::MimeCode::from_mime_str(&event.mime_type)
                .context("received Xiaomi clipboard MIME type is unsupported")?;
            if matches!(
                mime_code,
                crate::services::clipboard::topic_payload::MimeCode::Text
                    | crate::services::clipboard::topic_payload::MimeCode::Html
                    | crate::services::clipboard::topic_payload::MimeCode::TextAndHtml
            ) {
                anyhow::bail!("received Xiaomi file used a reserved textual MIME type");
            }
            let mut file =
                std::fs::File::open(&path).context("open received Xiaomi clipboard file")?;
            let mut digest = Sha256::new();
            let mut buffer = [0_u8; 64 * 1024];
            loop {
                let count = std::io::Read::read(&mut file, &mut buffer)
                    .context("hash received Xiaomi clipboard file")?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            Ok((path, digest.finalize().into()))
        })();
        let (path, content_sha256) = match result {
            Ok(result) => result,
            Err(error) => {
                self.set_last_error(format!("Accept Xiaomi clipboard file failed: {error}"));
                return;
            }
        };
        if !self.clipboard_sync_enabled() {
            return;
        }
        let received = Instant::now();
        // 同一公告可包含内容相同但名称或 MIME 不同的多个文件，不能仅以文件哈希合并。
        let mut identity_digest = Sha256::new();
        identity_digest.update(content_sha256);
        identity_digest.update(event.file_name.as_bytes());
        identity_digest.update([0]);
        identity_digest.update(event.mime_type.as_bytes());
        let Some(plan) = self.clipboard.recent_xiaomi_events.lock().unwrap().begin(
            &event.source_device_id,
            event.sequence_known.then_some(event.sequence_id),
            identity_digest.finalize().into(),
            false,
            received,
        ) else {
            return;
        };

        let is_image = event.mime_type.starts_with("image/");
        // 部分小米设备会发布 `image/heic` / `image/heif`；虽然本地轻量解码器仅覆盖直接写入 RGBA 剪贴板所需格式，
        // 这些文件仍是有效的剪贴板媒体。解码不可用时保留已下载文件并回退为文件剪贴板处理，不能因解码器限制丢弃有效传输。
        let mut image_decode_error = None;
        let decoded_image = if plan.system && is_image {
            match decode_clipboard_image_path(&path) {
                Ok(image) => Some(image),
                Err(error) => {
                    image_decode_error =
                        Some(format!("Decode received Xiaomi image failed: {error}"));
                    None
                }
            }
        } else {
            None
        };
        let is_video = event.mime_type.starts_with("video/");
        let source_device_name = bounded_metadata(event.source_device_name);
        let file_name = event.file_name.trim().to_owned();
        let record = ClipboardRecord {
            id: 0,
            content: path.to_string_lossy().into_owned(),
            mime_type: event.mime_type,
            is_across_devices: true,
            source_device_id: Some(bounded_metadata(event.source_device_id)),
            source_device_name: Some(source_device_name.clone()),
            source_device_type: Some(bounded_metadata(event.source_device_type)),
            created_at_ms: if event.created_at_ms > 0 {
                event.created_at_ms
            } else {
                chrono::Utc::now().timestamp_millis()
            },
            is_favorite: false,
        };
        let (clipboard_result, history_result) = plan.execute(|| {
            self.arm_remote_clipboard_restore_timer(Instant::now());
            if let Some(image) = decoded_image.as_ref() {
                self.write_decoded_clipboard_image(image)
            } else {
                self.write_clipboard_files(&[path.clone()])
            }
        }, || self.enqueue_record_with_storage(record));
        self.record_clipboard_outcome(plan, clipboard_result.as_ref(), history_result.as_ref(), Some(&path));
        // 仅实际成功写入系统剪贴板的那一轮触发提示；补写历史不重复弹窗。
        if matches!(clipboard_result, Some(Ok(()))) {
            if let Some(error) = image_decode_error { self.set_last_error(error); }
            if self.tray_flash_enabled() {
                self.trigger_tray_flash();
            }
            if self.notifications_enabled() {
                let media_kind = if is_image {
                    "图片"
                } else if is_video {
                    "视频"
                } else {
                    "文件"
                };
                crate::host::notify::media_received(media_kind, &file_name, Some(&source_device_name));
            }
        }
    }

    pub(super) fn handle_xiaomi_service_message(self: &Arc<Self>, stop: &interconnect_core::driver_api::StopToken, message: XiaomiServiceMessage) {
        match message {
            XiaomiServiceMessage::Clipboard(event) => {
                self.handle_xiaomi_clipboard_event(stop, event);
                return;
            }
            XiaomiServiceMessage::Route(event) => {
                if !event.ip.is_empty() && event.kcp_port > 0 && event.kcp_port <= u32::from(u16::MAX) {
                    if let Ok(guard) = self.transport.discovery.lock() {
                        if let Some(disc) = guard.as_ref() {
                            disc.update_device_wlan_endpoint(
                                &event.device_id,
                                &event.device_name,
                                &event.ip,
                                event.kcp_port as u16,
                            );
                        }
                    }
                }
                if !event.device_name.is_empty()
                    || !event.model_name.is_empty()
                    || !event.market_name.is_empty()
                    || event.screen_state.is_some()
                    || !event.capabilities.is_empty()
                {
                    self.record_peer_device_metadata(
                        &event.device_id,
                        &event.device_name,
                        &event.model_name,
                        &event.market_name,
                        event.screen_state,
                        &event.lyra_version,
                        &event.ssid,
                        &event.capabilities,
                    );
                }
                let Some(connected) = event.connected else {
                    return;
                };
                let id_upper = event.device_id.trim().to_ascii_uppercase();
                let active_devices = {
                    let mut devices = self.transport.connected_xiaomi_devices.lock().unwrap();
                    if connected {
                        devices.insert(id_upper.clone());
                    } else {
                        devices.remove(&id_upper);
                    }
                    devices.len()
                };
                if !connected {
                    tracing::debug!(%id_upper, "Xiaomi helper route disconnected; retaining cached WLAN endpoint for reconnect");
                }
                if active_devices == 0 {
                    self.transport
                        .client
                        .mark_transport_disconnected();
                } else {
                    self.transport
                        .client
                        .mark_message_center_ready(active_devices);
                    *self.last_error.lock().unwrap() = None;
                }
            }
            XiaomiServiceMessage::Diagnostic(code) => {
                self.set_last_error(format!(
                    "Диагностика синхронизации Xiaomi: {}",
                    xiaomi_diagnostic_message(&code)
                ));
            }
        }
        self.changes.notify(super::Domain::Device);
    }

}

#[cfg(test)]
mod clipboard_text_dedup_tests {
    use super::*;
    use super::super::clipboard_delivery::DEDUP_WINDOW;
    use std::time::Duration;

    fn record(text: &str, source: Option<&str>) -> ClipboardRecord {
        ClipboardRecord {
            id: 0,
            content: text.to_owned(),
            mime_type: "text/plain".into(),
            is_across_devices: source.is_some(),
            source_device_id: source.map(str::to_owned),
            source_device_name: None,
            source_device_type: None,
            created_at_ms: 0,
            is_favorite: false,
        }
    }

    #[test]
    fn repeated_phone_text_is_accepted_after_a_newer_clipboard_change() {
        let mut recent = ClipboardDeliveryBook::default();
        let now = Instant::now();
        let first = register_xiaomi_clipboard_text_event(
            &mut recent, &[], "phone", None, "A", now
        ).unwrap();
        let phone_a = record("A", Some("phone"));
        recent.settle(first, Some(&Ok(())), Some(&Ok((phone_a.clone(), true))), now);
        assert!(register_xiaomi_clipboard_text_event(
            &mut recent, &[phone_a.clone()], "phone", None, "A", now
        ).is_none());

        for source in [None, Some("another phone")] {
            let records = [record("B", source), phone_a.clone()];
            let after_window = now + DEDUP_WINDOW + Duration::from_millis(1);
            assert!(register_xiaomi_clipboard_text_event(
                &mut recent, &records, "phone", None, "A", after_window
            ).is_some());
            assert!(register_xiaomi_clipboard_text_event(
                &mut recent, &records, "phone", None, "A", after_window
            ).is_none());
            recent.clear();
        }
    }

    #[test]
    fn local_record_with_same_text_does_not_block_remote_device_record() {
        let mut recent = ClipboardDeliveryBook::default();
        let now = Instant::now();
        let local_first = record("tty7pair", None);

        // 栈顶是「本机」同文记录时，远端设备复制同一内容仍应独立入库为远端设备记录。
        assert!(register_xiaomi_clipboard_text_event(
            &mut recent,
            &[local_first.clone()],
            "phone",
            None,
            "tty7pair",
            now,
        ).is_some());
        // 同一远端设备紧接着的重复通道投递仍被去重。
        assert!(register_xiaomi_clipboard_text_event(
            &mut recent,
            &[local_first],
            "phone",
            None,
            "tty7pair",
            now,
        ).is_none());
    }

    #[test]
    fn known_sequence_distinguishes_repeated_content_and_deduplicates_cross_transport_delivery() {
        let mut recent = ClipboardDeliveryBook::default();
        let now = Instant::now();
        let records = [record("A", Some("abcdef01"))];
        assert!(register_xiaomi_clipboard_text_event(&mut recent, &records, "abcdef01", Some(0), "A", now).is_some());
        assert!(register_xiaomi_clipboard_text_event(&mut recent, &records, "ABCDEF01", Some(0), "A", now).is_none());
        assert!(register_xiaomi_clipboard_text_event(&mut recent, &records, "abcdef01", Some(1), "A", now).is_some());
    }
}

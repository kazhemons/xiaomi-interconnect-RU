//! 对界面只提供可展示的错误。原始错误在边界记录，不把路径、凭证或响应正文拼入提示。

pub(crate) type AppResult<T> = Result<T, AppError>;

/// 小米账号登录流程面向界面的稳定错误分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum LoginError {
    InvalidCredentials,
    CaptchaRequired,
    RateLimited,
    NoVerifyChannel,
    SendCodeFailed,
    InvalidVerificationCode,
    NetworkUnavailable,
    ServiceUnavailable,
    AuthorizationFailed,
    /// 获取扫码登录二维码失败。
    QrCreateFailed,
    /// 扫码登录二维码已过期。
    QrExpired,
    /// 用户在手机端取消了扫码登录。
    QrCancelled,
    /// 扫码登录触发安全验证，需要改用密码登录。
    QrVerificationRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum AppError {
    NotLoggedIn,
    Login(LoginError),
    DeviceOffline,
    UnsupportedDevice,
    PermissionDenied,
    ServiceDisabled,
    TransferRejected,
    Timeout,
    Cancelled,
    InvalidInput,
    FileAlreadyExists,
    Internal(String),
}

impl AppError {
    /// 仅按稳定的命令码分类，不解析业务层的人类可读消息。
    pub(crate) fn from_code(code: &str) -> Self {
        match code {
            "not_logged_in" | "account_required" => Self::NotLoggedIn,
            "no_eligible_device"
            | "device_offline"
            | "cast_unavailable"
            | "hotspot_route_unavailable" => Self::DeviceOffline,
            "device_not_supported" => Self::UnsupportedDevice,
            "permission_denied" => Self::PermissionDenied,
            "cross_device_flow_disabled" | "mirror_relay_disabled" | "service_disabled" => {
                Self::ServiceDisabled
            }
            "transfer_rejected" => Self::TransferRejected,
            "remote_file_already_exists" => Self::FileAlreadyExists,
            "timeout" => Self::Timeout,
            "cancelled" | "runtime_closed" => Self::Cancelled,
            "invalid_device_name" | "invalid_file" | "invalid_params" | "ambiguous_device" => {
                Self::InvalidInput
            }
            _ => {
                tracing::warn!(code, "Команда приложения не выполнена");
                Self::Internal(code.into())
            }
        }
    }
}

impl From<crate::runtime::CommandError> for AppError {
    fn from(error: crate::runtime::CommandError) -> Self {
        Self::from_code(error.code)
    }
}

impl From<crate::services::micloud::PassportLoginError> for AppError {
    fn from(error: crate::services::micloud::PassportLoginError) -> Self {
        use crate::services::micloud::PassportLoginError;
        match error {
            PassportLoginError::InvalidCredentials => Self::Login(LoginError::InvalidCredentials),
            PassportLoginError::CaptchaRequired => Self::Login(LoginError::CaptchaRequired),
            PassportLoginError::RateLimited => Self::Login(LoginError::RateLimited),
            PassportLoginError::NoVerifyChannel => Self::Login(LoginError::NoVerifyChannel),
            PassportLoginError::SendCodeFailed => Self::Login(LoginError::SendCodeFailed),
            PassportLoginError::InvalidVerificationCode => {
                Self::Login(LoginError::InvalidVerificationCode)
            }
            PassportLoginError::NetworkUnavailable => Self::Login(LoginError::NetworkUnavailable),
            PassportLoginError::Timeout => Self::Timeout,
            PassportLoginError::ServiceUnavailable => Self::Login(LoginError::ServiceUnavailable),
            PassportLoginError::StsFailed => Self::Login(LoginError::AuthorizationFailed),
            PassportLoginError::QrCreateFailed => Self::Login(LoginError::QrCreateFailed),
            PassportLoginError::QrExpired => Self::Login(LoginError::QrExpired),
            PassportLoginError::QrCancelled => Self::Login(LoginError::QrCancelled),
            PassportLoginError::QrVerificationRequired => {
                Self::Login(LoginError::QrVerificationRequired)
            }
        }
    }
}

impl From<anyhow::Error> for AppError {
    fn from(error: anyhow::Error) -> Self {
        if let Some(error) = error.downcast_ref::<Self>() {
            return error.clone();
        }
        if let Some(command) = error.downcast_ref::<crate::runtime::CommandError>() {
            return Self::from_code(command.code);
        }
        if let Some(login) = error.downcast_ref::<crate::services::micloud::PassportLoginError>() {
            return (*login).into();
        }
        if let Some(error) = error.downcast_ref::<std::io::Error>() {
            match error.kind() {
                std::io::ErrorKind::PermissionDenied => return Self::PermissionDenied,
                std::io::ErrorKind::TimedOut => return Self::Timeout,
                std::io::ErrorKind::NotConnected => return Self::DeviceOffline,
                std::io::ErrorKind::InvalidInput => return Self::InvalidInput,
                _ => {}
            }
        }
        if let Some(http) = error.downcast_ref::<reqwest::Error>() {
            if http.is_timeout() {
                return Self::Timeout;
            }
            match http.status().map(|s| s.as_u16()) {
                Some(401) => return Self::NotLoggedIn,
                Some(403) => return Self::PermissionDenied,
                _ => {}
            }
        }
        tracing::warn!(
            causes = error.chain().count(),
            "Операция приложения не удалась (чувствительный контекст опущен)"
        );
        Self::Internal("operation_failed".into())
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotLoggedIn => "Войдите в аккаунт Xiaomi заново",
            Self::Login(LoginError::InvalidCredentials) => "Неверный аккаунт или пароль — проверьте и повторите",
            Self::Login(LoginError::CaptchaRequired) => {
                "Вход потребовал CAPTCHA — повторите позже или подтвердите на сайте"
            }
            Self::Login(LoginError::RateLimited) => "Слишком много попыток — повторите позже",
            Self::Login(LoginError::NoVerifyChannel) => "Для аккаунта не настроена вторая проверка (SMS или почта)",
            Self::Login(LoginError::SendCodeFailed) => "Не удалось отправить код — повторите позже",
            Self::Login(LoginError::InvalidVerificationCode) => "Код неверен или истёк — проверьте и повторите",
            Self::Login(LoginError::NetworkUnavailable) => {
                "Не удалось подключиться к сервисам аккаунта Xiaomi — проверьте сеть и повторите"
            }
            Self::Login(LoginError::ServiceUnavailable) => "Сервисы аккаунта Xiaomi временно недоступны — повторите позже",
            Self::Login(LoginError::AuthorizationFailed) => "Авторизация аккаунта Xiaomi не завершена — повторите позже",
            Self::Login(LoginError::QrCreateFailed) => "Не удалось получить QR-код — проверьте сеть и повторите",
            Self::Login(LoginError::QrExpired) => "QR-код устарел — обновите и повторите",
            Self::Login(LoginError::QrCancelled) => "Вход по QR-коду отменён на телефоне — отсканируйте заново",
            Self::Login(LoginError::QrVerificationRequired) => {
                "Аккаунт требует подтверждения безопасности — войдите по паролю"
            }
            Self::DeviceOffline => "Устройство офлайн — проверьте подключение и повторите",
            Self::UnsupportedDevice => "Устройство не поддерживает эту функцию",
            Self::PermissionDenied => "Нет прав на операцию — проверьте разрешения",
            Self::ServiceDisabled => "Включите нужный сервис в «Настройки → Экосистема»",
            Self::TransferRejected => "Отклонено получателем",
            Self::Timeout => "Таймаут операции — повторите",
            Self::Cancelled => "Операция отменена",
            Self::InvalidInput => "Проверьте введённые данные или выбранное устройство",
            Self::FileAlreadyExists => "Цель уже существует — выберите другое имя",
            Self::Internal(code) if code == "macbook_enrolment_failed" => {
                "Не удалось завершить запрос — проверьте аккаунт, сеть и отдельный архив. Существующий сертификат не перезаписывается"
            }
            Self::Internal(code) if code == "join_code_unavailable" => {
                "Убедитесь: идентичность MacBook готова, пересылка между устройствами включена, LAN подключена"
            }
            Self::Internal(code) if code == "macbook_switch_failed" => {
                "Проверьте отдельный архив MacBook, сертификат и состояние WLAN-слушателя. Новый сертификат не запрашивался"
            }
            Self::Internal(code) if code == "identity_switch_failed" => {
                "Проверьте архив компьютера, сертификат и состояние сервисов интерконнекта"
            }
            Self::Internal(code) if code == "cloud_peer_unavailable" => {
                "Убедитесь: аутентификация того же аккаунта выполнена, поиск устройств на телефоне включён, облачное устройство не привязано к другому"
            }
            Self::Internal(code) if code == "remote_file_rename_failed" => {
                "Убедитесь: файловый сервис телефона подключён, исходный файл существует, целевое имя свободно"
            }
            Self::Internal(_) => "Операция не удалась — повторите или посмотрите диагностический лог",
        })
    }
}

impl std::error::Error for AppError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_codes_and_io_causes_do_not_expose_raw_messages() {
        assert_eq!(
            AppError::from_code("cross_device_flow_disabled"),
            AppError::ServiceDisabled
        );
        assert_eq!(
            AppError::from_code("device_not_supported"),
            AppError::UnsupportedDevice
        );
        assert_eq!(AppError::UnsupportedDevice.to_string(), "Устройство не поддерживает эту функцию");
        let io = std::io::Error::new(std::io::ErrorKind::TimedOut, "private-context");
        assert_eq!(
            AppError::from(anyhow::Error::new(io).context("private-context")),
            AppError::Timeout
        );
        let internal = AppError::from(anyhow::anyhow!("private-context"));
        assert!(!internal.to_string().contains("private-context"));
    }

    #[test]
    fn passport_login_errors_preserve_user_facing_classification_without_raw_context() {
        use crate::services::micloud::PassportLoginError;

        let cases = [
            (
                PassportLoginError::InvalidCredentials,
                AppError::Login(LoginError::InvalidCredentials),
                "Неверный аккаунт или пароль — проверьте и повторите",
            ),
            (
                PassportLoginError::CaptchaRequired,
                AppError::Login(LoginError::CaptchaRequired),
                "Вход потребовал CAPTCHA — повторите позже или подтвердите на сайте",
            ),
            (
                PassportLoginError::RateLimited,
                AppError::Login(LoginError::RateLimited),
                "Слишком много попыток — повторите позже",
            ),
            (
                PassportLoginError::NoVerifyChannel,
                AppError::Login(LoginError::NoVerifyChannel),
                "Для аккаунта не настроена вторая проверка (SMS или почта)",
            ),
            (
                PassportLoginError::SendCodeFailed,
                AppError::Login(LoginError::SendCodeFailed),
                "Не удалось отправить код — повторите позже",
            ),
            (
                PassportLoginError::InvalidVerificationCode,
                AppError::Login(LoginError::InvalidVerificationCode),
                "Код неверен или истёк — проверьте и повторите",
            ),
            (
                PassportLoginError::NetworkUnavailable,
                AppError::Login(LoginError::NetworkUnavailable),
                "Не удалось подключиться к сервисам аккаунта Xiaomi — проверьте сеть и повторите",
            ),
            (
                PassportLoginError::Timeout,
                AppError::Timeout,
                "Таймаут операции — повторите",
            ),
            (
                PassportLoginError::ServiceUnavailable,
                AppError::Login(LoginError::ServiceUnavailable),
                "Сервисы аккаунта Xiaomi временно недоступны — повторите позже",
            ),
            (
                PassportLoginError::StsFailed,
                AppError::Login(LoginError::AuthorizationFailed),
                "Авторизация аккаунта Xiaomi не завершена — повторите позже",
            ),
            (
                PassportLoginError::QrCreateFailed,
                AppError::Login(LoginError::QrCreateFailed),
                "Не удалось получить QR-код — проверьте сеть и повторите",
            ),
            (
                PassportLoginError::QrExpired,
                AppError::Login(LoginError::QrExpired),
                "QR-код устарел — обновите и повторите",
            ),
            (
                PassportLoginError::QrCancelled,
                AppError::Login(LoginError::QrCancelled),
                "Вход по QR-коду отменён на телефоне — отсканируйте заново",
            ),
            (
                PassportLoginError::QrVerificationRequired,
                AppError::Login(LoginError::QrVerificationRequired),
                "Аккаунт требует подтверждения безопасности — войдите по паролю",
            ),
        ];

        for (source, expected, expected_message) in cases {
            let direct = AppError::from(source);
            assert_eq!(direct, expected);
            assert_eq!(direct.to_string(), expected_message);

            let wrapped = AppError::from(anyhow::Error::new(source).context("private-raw-body"));
            assert_eq!(wrapped, expected);
            assert_eq!(wrapped.to_string(), expected_message);
            assert!(!wrapped.to_string().contains("private-raw-body"));
        }
    }
}

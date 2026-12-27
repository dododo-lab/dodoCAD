use thiserror::Error;

pub type Result<T> = std::result::Result<T, CadError>;

/// 사용자에게 보여 줄 수 있는 커널 오류. JNI 오류 코드와 일대일로 대응한다.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum CadError {
    #[error("{0}")]
    InvalidGeometry(String),
    #[error("잠긴 레이어입니다: {0}")]
    LayerLocked(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    InvalidProfile(String),
    #[error("DXF 오류: {0}")]
    Dxf(String),
    /// 사용자에게 그대로 보여 줄 완성된 문장이다.
    #[error("{0}")]
    Dwg(String),
    #[error("문서 오류: {0}")]
    Json(String),
    #[error("지원하지 않는 문서 버전입니다: {0}")]
    UnsupportedVersion(u64),
}

impl CadError {
    pub(crate) fn geometry(message: impl Into<String>) -> Self {
        Self::InvalidGeometry(message.into())
    }
    pub(crate) fn profile(message: impl Into<String>) -> Self {
        Self::InvalidProfile(message.into())
    }
}

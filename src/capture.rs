use crate::eventlog;
use crate::frame::Frame;
use crate::storage::{self, CaptureKind};
use std::path::{Path, PathBuf};

pub const THU_MUC_ANH: &str = "captures";
pub const TEP_SU_KIEN: &str = "events.csv";

/// Lưu hình thành file JPEG theo giờ hiện tại và ghi một dòng vào nhật ký.
pub fn chup(frame: &Frame, kind: CaptureKind) -> anyhow::Result<PathBuf> {
    let bay_gio = chrono::Local::now().naive_local();
    let duong_dan = storage::capture_path(Path::new(THU_MUC_ANH), bay_gio, kind);

    storage::save_jpeg(frame, &duong_dan)?;

    let ten_file = duong_dan
        .file_name()
        .map(|ten| ten.to_string_lossy().into_owned())
        .unwrap_or_default();
    eventlog::append_event(Path::new(TEP_SU_KIEN), bay_gio, kind.ten(), &ten_file)?;

    Ok(duong_dan)
}

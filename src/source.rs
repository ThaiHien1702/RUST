use crate::frame::Frame;
use ffmpeg_sidecar::command::FfmpegCommand;

pub fn grab_one(device: &str) -> anyhow::Result<Frame> {
    let mut child = FfmpegCommand::new_with_path("./ffmpeg.exe")
        .hide_banner()
        .format("dshow")
        .input(format!("video={device}"))
        .frames(1)
        .rawvideo()
        .spawn()?;

    let hinh = child
        .iter()?
        .filter_frames()
        .next()
        .ok_or_else(|| anyhow::anyhow!("ffmpeg không trả về hình nào"))?;

    Frame::from_raw(hinh.width, hinh.height, hinh.data)
        .ok_or_else(|| anyhow::anyhow!("hình từ ffmpeg sai kích thước"))
}

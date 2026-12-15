use crate::frame::Frame;
use ffmpeg_sidecar::child::FfmpegChild;
use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::FfmpegEvent;
use ffmpeg_sidecar::iter::FfmpegIterator;

pub struct FrameStream {
    _child: FfmpegChild,
    events: FfmpegIterator,
}

impl FrameStream {
    pub fn open(device: &str) -> anyhow::Result<FrameStream> {
        let mut child = FfmpegCommand::new_with_path("./ffmpeg.exe")
            .hide_banner()
            .format("dshow")
            .input(format!("video={device}"))
            .rawvideo()
            .spawn()?;
        let events = child.iter()?;
        Ok(FrameStream {
            _child: child,
            events,
        })
    }

    pub fn next_frame(&mut self) -> Option<Frame> {
        loop {
            match self.events.next()? {
                FfmpegEvent::OutputFrame(hinh) => {
                    return Frame::from_raw(hinh.width, hinh.height, hinh.data);
                }
                _ => continue,
            }
        }
    }
}

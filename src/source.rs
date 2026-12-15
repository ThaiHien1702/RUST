use crate::frame::Frame;
use eframe::egui;
use ffmpeg_sidecar::child::FfmpegChild;
use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::FfmpegEvent;
use ffmpeg_sidecar::iter::FfmpegIterator;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TrySendError, sync_channel};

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

/// Hai đầu nhận hình: một cho giao diện, một cho luồng phân tích.
pub struct ReaderOutputs {
    pub ui: Receiver<Arc<Frame>>,
    pub analysis: Receiver<Arc<Frame>>,
}

/// Tạo luồng đọc hình từ camera. Mỗi hình được chia cho cả giao diện và luồng phân tích.
pub fn spawn_reader(device: String, ctx: egui::Context) -> ReaderOutputs {
    let (gui_ui, nhan_ui) = sync_channel(1);
    let (gui_phan_tich, nhan_phan_tich) = sync_channel(1);

    std::thread::spawn(move || {
        let mut stream = match FrameStream::open(&device) {
            Ok(stream) => stream,
            Err(loi) => {
                println!("Lỗi: {loi}");
                return;
            }
        };

        while let Some(hinh) = stream.next_frame() {
            let hinh = Arc::new(hinh);

            // Bên nào chưa kịp lấy hình trước thì bỏ hình này, không chờ.
            let _ = gui_phan_tich.try_send(Arc::clone(&hinh));
            if let Err(TrySendError::Disconnected(_)) = gui_ui.try_send(hinh) {
                break; // Giao diện đã đóng.
            }
            ctx.request_repaint();
        }
    });

    ReaderOutputs {
        ui: nhan_ui,
        analysis: nhan_phan_tich,
    }
}

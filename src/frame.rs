pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Frame {
    pub fn from_raw(width: u32, height: u32, rgb: Vec<u8>) -> Option<Frame> {
        let so_byte_dung = width as usize * height as usize * 3;

        if rgb.len() == so_byte_dung {
            Some(Frame { width, height, rgb })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_dung_kich_thuoc() {
        let frame = Frame::from_raw(2, 2, vec![0; 12]);
        assert!(frame.is_some());
    }

    #[test]
    fn frame_sai_kich_thuoc() {
        let frame = Frame::from_raw(2, 2, vec![0; 11]);
        assert!(frame.is_none());
    }
}

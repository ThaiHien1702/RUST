/// Tên 80 loại vật của bộ dữ liệu COCO mà YOLOX nhận ra được,
/// đúng theo số thứ tự `class_id` của mô hình.
pub const NAMES: [&str; 80] = [
    "người",
    "xe đạp",
    "ô tô",
    "xe máy",
    "máy bay",
    "xe buýt",
    "tàu hoả",
    "xe tải",
    "thuyền",
    "đèn giao thông",
    "trụ cứu hoả",
    "biển dừng",
    "đồng hồ đỗ xe",
    "ghế băng",
    "chim",
    "mèo",
    "chó",
    "ngựa",
    "cừu",
    "bò",
    "voi",
    "gấu",
    "ngựa vằn",
    "hươu cao cổ",
    "ba lô",
    "ô (dù)",
    "túi xách",
    "cà vạt",
    "va li",
    "đĩa ném",
    "ván trượt tuyết đôi",
    "ván trượt tuyết đơn",
    "quả bóng",
    "diều",
    "gậy bóng chày",
    "găng bóng chày",
    "ván trượt",
    "ván lướt sóng",
    "vợt tennis",
    "chai",
    "ly rượu",
    "cốc",
    "nĩa",
    "dao",
    "thìa",
    "bát",
    "chuối",
    "táo",
    "bánh mì kẹp",
    "cam",
    "bông cải xanh",
    "cà rốt",
    "xúc xích kẹp",
    "pizza",
    "bánh vòng",
    "bánh ngọt",
    "ghế",
    "ghế sofa",
    "chậu cây",
    "giường",
    "bàn ăn",
    "bồn cầu",
    "ti vi",
    "máy tính xách tay",
    "chuột máy tính",
    "điều khiển từ xa",
    "bàn phím",
    "điện thoại",
    "lò vi sóng",
    "lò nướng",
    "máy nướng bánh mì",
    "bồn rửa",
    "tủ lạnh",
    "sách",
    "đồng hồ",
    "lọ hoa",
    "kéo",
    "gấu bông",
    "máy sấy tóc",
    "bàn chải đánh răng",
];

/// Tên của một loại; số ngoài khoảng thì trả về "?" thay vì làm văng ứng dụng.
pub fn ten(class_id: usize) -> &'static str {
    NAMES.get(class_id).copied().unwrap_or("?")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vai_loai_hay_dung_dung_so() {
        assert_eq!(ten(0), "người");
        assert_eq!(ten(2), "ô tô");
        assert_eq!(ten(16), "chó");
        assert_eq!(ten(39), "chai");
        assert_eq!(ten(41), "cốc");
        assert_eq!(ten(67), "điện thoại");
        assert_eq!(ten(79), "bàn chải đánh răng");
    }

    #[test]
    fn so_ngoai_khoang() {
        assert_eq!(ten(80), "?");
        assert_eq!(ten(usize::MAX), "?");
    }

    #[test]
    fn khong_co_ten_trung_hay_rong() {
        for (i, ten) in NAMES.iter().enumerate() {
            assert!(!ten.is_empty());
            assert!(!NAMES[..i].contains(ten), "tên bị lặp: {ten}");
        }
    }
}

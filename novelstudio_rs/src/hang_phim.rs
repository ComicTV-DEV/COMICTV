//! Mô hình hãng phim: hội đồng sản xuất (31 vai), dây chuyền 14 công đoạn từ Concept Art tới Final Cut,
//! danh mục công cụ ngoài (Blender, Unreal, AI 3D...) và bảng tiến độ của một dự án.
//!
//! Nguyên tắc trung thực: mỗi vai và mỗi công đoạn ghi rõ HIỆN app đang làm tới đâu (`hien_trang`):
//! - `co`: đã có trong app và kiểm được;
//! - `ban_2d`: có bản thay thế 2D (ảnh keyframe + Ken Burns = animatic/motion comic), chưa phải 3D;
//! - `chua`: chưa có, nằm trong lộ trình (giai đoạn ghi ở `giai_doan`).
//!
//! Không công đoạn nào được báo "xong" chỉ vì có trong danh sách.

use crate::cau_hinh::CauHinh;
use crate::du_an::DuAn;
use crate::quy_trinh::CAC_BUOC;
use crate::tien_ich::doc_json;
use serde_json::{Value, json};

pub struct Vai {
    pub ma: &'static str,
    pub ten: &'static str,
    pub bo_phan: &'static str,
    pub viec: &'static str,
    /// Phần app đang đảm nhận vai này (mô-đun / bước / kiểm tra), hoặc "" nếu chưa có.
    pub trong_app: &'static str,
    pub hien_trang: &'static str,
}

const fn v(
    ma: &'static str,
    ten: &'static str,
    bo_phan: &'static str,
    viec: &'static str,
    trong_app: &'static str,
    hien_trang: &'static str,
) -> Vai {
    Vai {
        ma,
        ten,
        bo_phan,
        viec,
        trong_app,
        hien_trang,
    }
}

pub const HOI_DONG_SAN_XUAT: [Vai; 31] = [
    v(
        "executive_producer",
        "Executive Producer",
        "điều hành",
        "ngân sách, quyền tác giả, duyệt phát hành",
        "cổng API + ngân sách dự án + hồ sơ quyền + cổng xuất bản (người thật)",
        "co",
    ),
    v(
        "film_director",
        "Film Director",
        "đạo diễn",
        "tầm nhìn, nhịp phim, diễn xuất, duyệt shot",
        "bước 4: dien_anh (lý do nghệ thuật, mục đích kể chuyện) + duyệt shot của người",
        "co",
    ),
    v(
        "creative_director",
        "Creative Director",
        "đạo diễn",
        "phong cách tổng thể, Color/Animation Bible",
        "bible_phim (hoat_hinh, mau_sac) + cau_hinh.phim",
        "co",
    ),
    v(
        "screenwriter",
        "Screenwriter",
        "kịch bản",
        "chuyển thể chương thành shot, lời dẫn, thoại",
        "bước 4 Kịch bản (Claude)",
        "co",
    ),
    v(
        "story_editor",
        "Story Editor",
        "kịch bản",
        "biên tập truyện trước chuyển thể",
        "hội đồng thẩm định: viết lại + Style DNA",
        "co",
    ),
    v(
        "script_supervisor",
        "Script Supervisor",
        "kịch bản",
        "continuity giữa shot và cảnh",
        "qa_phim: lien_tuc (địa điểm, thời điểm, 180 độ, tên khớp Bible)",
        "co",
    ),
    v(
        "dop",
        "Director of Photography",
        "hình ảnh",
        "ngôn ngữ máy, ánh sáng, ống kính",
        "dien_anh + Camera/Lighting Bible",
        "co",
    ),
    v(
        "cinematographer",
        "Cinematographer",
        "hình ảnh",
        "bố cục, chiều sâu trường ảnh",
        "dien_anh (bo_cuc, do_sau_truong_anh)",
        "co",
    ),
    v(
        "camera_operator",
        "Camera Operator",
        "hình ảnh",
        "thực hiện chuyển động máy",
        "trình dựng 2D quy đổi chuyển động máy sang Ken Burns; camera 3D thật chờ Blender",
        "ban_2d",
    ),
    v(
        "storyboard_artist",
        "Storyboard Artist",
        "tiền kỳ",
        "khung hình từng shot",
        "bước 5 ảnh keyframe (Gemini)",
        "ban_2d",
    ),
    v(
        "previs_director",
        "Previsualization Director",
        "tiền kỳ",
        "animatic, layout thô",
        "bước 7 dựng animatic 2D; previs 3D chờ Blender",
        "ban_2d",
    ),
    v(
        "character_designer",
        "Character Designer",
        "tạo hình",
        "thiết kế nhân vật, turnaround",
        "Character Bible + bước 3 (ảnh mốc)",
        "ban_2d",
    ),
    v(
        "modeler_3d",
        "3D Modeler",
        "tạo hình",
        "dựng mô hình 3D",
        "tạo mô hình nhân vật qua Meshy (mo-hinh-3d) hoặc nhận tệp .glb",
        "co",
    ),
    v(
        "character_rigger",
        "Character Rigger",
        "tạo hình",
        "xương, skin, blendshape mặt",
        "Meshy gắn xương tự động; animatic chạy động tác có sẵn trong .glb",
        "co",
    ),
    v(
        "animation_director",
        "Animation Director",
        "diễn hoạt",
        "chuẩn diễn xuất, nguyên tắc chuyển động",
        "Animation Bible",
        "co",
    ),
    v(
        "character_animator",
        "Character Animator",
        "diễn hoạt",
        "diễn hoạt nhân vật",
        "khẩu hình theo lời thoại (Rhubarb) + động tác .glb trong animatic; clip Kling cho cảnh cao trào; phủ phong cách AI (Gemini + Kling) lên animatic",
        "co",
    ),
    v(
        "mocap_specialist",
        "Motion Capture Specialist",
        "diễn hoạt",
        "mocap từ video / text-to-motion",
        "",
        "chua",
    ),
    v(
        "environment_artist",
        "Environment Artist",
        "mỹ thuật",
        "dựng môi trường",
        "Environment Bible; dựng 3D chờ giai đoạn 3",
        "ban_2d",
    ),
    v(
        "set_designer",
        "Set Designer",
        "mỹ thuật",
        "bố trí bối cảnh, sơ đồ mặt bằng",
        "Environment Bible (so_do_mat_bang cần người chốt)",
        "ban_2d",
    ),
    v(
        "prop_designer",
        "Prop Designer",
        "mỹ thuật",
        "đạo cụ, vũ khí, sủng thú",
        "Prop Bible",
        "co",
    ),
    v(
        "lighting_director",
        "Lighting Director",
        "ánh sáng",
        "thiết kế ánh sáng, continuity ánh sáng",
        "Lighting Bible + qa_phim anh_sang",
        "co",
    ),
    v(
        "vfx_supervisor",
        "VFX Supervisor",
        "kỹ xảo",
        "hiệu ứng, phép thuật, hạt",
        "",
        "chua",
    ),
    v(
        "sound_designer",
        "Sound Designer",
        "âm thanh",
        "lồng tiếng, nhạc, tiếng động",
        "bước 6 (Google TTS + nhạc nền); tiếng động chưa có",
        "ban_2d",
    ),
    v(
        "film_editor",
        "Film Editor",
        "hậu kỳ",
        "dựng, nhịp, chuyển cảnh",
        "bước 7 FFmpeg theo chuyen_canh của đạo diễn",
        "co",
    ),
    v(
        "colorist",
        "Colorist",
        "hậu kỳ",
        "chỉnh màu theo Color Bible",
        "Color Bible; LUT/DaVinci chờ giai đoạn 4",
        "chua",
    ),
    v(
        "compositor",
        "Compositor",
        "hậu kỳ",
        "ghép lớp, phụ đề",
        "bước 7: phụ đề, ghép âm thanh",
        "ban_2d",
    ),
    v(
        "technical_director",
        "Technical Director",
        "kỹ thuật",
        "chuẩn kỹ thuật, định dạng, render",
        "cấu hình media + kiểm định kỹ thuật bước 8",
        "co",
    ),
    v(
        "pipeline_engineer",
        "Pipeline Engineer",
        "kỹ thuật",
        "nối công cụ, dữ liệu, nhật ký",
        "bộ điều phối job + nhật ký băm chuỗi + adapter",
        "co",
    ),
    v(
        "film_qa_supervisor",
        "Film QA Supervisor",
        "kiểm định",
        "QA từng shot, chặn shot lỗi",
        "qa_phim + cổng xuất bản",
        "co",
    ),
    v(
        "literary_editor",
        "Literary Editor",
        "văn học",
        "Style DNA, giọng nhân vật, chống văn AI",
        "van_phong + giám khảo A của hội đồng",
        "co",
    ),
    v(
        "independent_critic",
        "Independent Critic",
        "văn học",
        "phê bình độc lập, chấm chéo",
        "giám khảo B của hội đồng (chấm độc lập)",
        "co",
    ),
];

pub struct CongDoan {
    pub ma: &'static str,
    pub ten: &'static str,
    pub dau_ra: &'static str,
    pub cong_cu: &'static [&'static str],
    pub giai_doan: u8,
}

const fn cd(
    ma: &'static str,
    ten: &'static str,
    dau_ra: &'static str,
    cong_cu: &'static [&'static str],
    giai_doan: u8,
) -> CongDoan {
    CongDoan {
        ma,
        ten,
        dau_ra,
        cong_cu,
        giai_doan,
    }
}

/// 14 công đoạn. `giai_doan`: giai đoạn lộ trình làm bản 3D (1 = đã làm ở PR này).
pub const DAY_CHUYEN: [CongDoan; 14] = [
    cd(
        "concept_art",
        "Concept Art",
        "ảnh tham chiếu nhân vật/bối cảnh theo Bible",
        &["gemini_anh"],
        2,
    ),
    cd(
        "storyboard",
        "Storyboard",
        "shot list có ngôn ngữ điện ảnh + keyframe",
        &["claude", "gemini_anh"],
        1,
    ),
    cd(
        "animatic",
        "Animatic",
        "video thô: keyframe + thời lượng + lời đọc",
        &["ffmpeg", "google_tts"],
        1,
    ),
    cd(
        "modeling",
        "Modeling",
        "mô hình 3D nhân vật, bối cảnh, đạo cụ (.glb)",
        &["trellis2", "hunyuan3d", "meshy", "blender"],
        3,
    ),
    cd(
        "texturing",
        "Texturing",
        "vật liệu PBR",
        &["trellis2", "meshy", "substance"],
        3,
    ),
    cd(
        "rigging",
        "Rigging",
        "xương + skin + blendshape mặt",
        &["meshy", "unirig", "accurig", "blender"],
        3,
    ),
    cd(
        "layout",
        "Layout",
        "đặt máy, nhân vật, bối cảnh theo khối dien_anh",
        &["blender"],
        2,
    ),
    cd(
        "animation",
        "Animation",
        "diễn hoạt thân + mặt + khẩu hình",
        &[
            "meshy",
            "kimodo",
            "hy_motion",
            "gvhmr",
            "rhubarb",
            "audio2face",
        ],
        3,
    ),
    cd(
        "lighting",
        "Lighting",
        "ánh sáng theo Lighting Bible",
        &["blender"],
        2,
    ),
    cd(
        "vfx",
        "VFX",
        "hiệu ứng, hạt, phép thuật",
        &["blender", "houdini"],
        4,
    ),
    cd(
        "rendering",
        "Rendering",
        "khung hình EEVEE/Cycles hoặc Unreal MRQ",
        &["blender", "unreal"],
        2,
    ),
    cd(
        "compositing",
        "Compositing",
        "ghép lớp, phụ đề, tiêu đề",
        &["ffmpeg", "blender"],
        1,
    ),
    cd(
        "color_grading",
        "Color Grading",
        "LUT theo Color Bible",
        &["ffmpeg", "davinci"],
        4,
    ),
    cd(
        "final_cut",
        "Final Cut",
        "bản dựng cuối, chỉ shot đã duyệt",
        &["ffmpeg"],
        1,
    ),
];

pub struct CongCuNgoai {
    pub ma: &'static str,
    pub ten: &'static str,
    pub tich_hop: &'static str,
    pub giay_phep: &'static str,
    pub chi_phi: &'static str,
    pub chay_local: &'static str,
    pub nguon: &'static str,
}

const fn cc(
    ma: &'static str,
    ten: &'static str,
    tich_hop: &'static str,
    giay_phep: &'static str,
    chi_phi: &'static str,
    chay_local: &'static str,
    nguon: &'static str,
) -> CongCuNgoai {
    CongCuNgoai {
        ma,
        ten,
        tich_hop,
        giay_phep,
        chi_phi,
        chay_local,
        nguon,
    }
}

/// Danh mục công cụ (tra cứu 12/2026; giá và giấy phép phải đối chiếu lại trước khi dùng).
pub const CONG_CU: [CongCuNgoai; 21] = [
    cc(
        "claude",
        "Claude API",
        "đã nối (adapter + cổng)",
        "thương mại",
        "theo token",
        "không",
        "https://platform.claude.com/en/docs/about-claude/pricing",
    ),
    cc(
        "gemini_anh",
        "Gemini ảnh",
        "đã nối",
        "thương mại",
        "~0,034 USD/ảnh 1K",
        "không",
        "https://ai.google.dev/gemini-api/docs/pricing",
    ),
    cc(
        "kling",
        "Kling 3.0",
        "đã nối",
        "thương mại",
        "~0,084 USD/giây (bên thứ ba)",
        "không",
        "https://kling.ai/dev/pricing",
    ),
    cc(
        "google_tts",
        "Google Cloud TTS",
        "đã nối",
        "thương mại",
        "4 USD/1 triệu ký tự (WaveNet)",
        "không",
        "https://cloud.google.com/text-to-speech/pricing",
    ),
    cc(
        "ffmpeg",
        "FFmpeg",
        "đã nối (CLI)",
        "LGPL/GPL",
        "0",
        "có",
        "https://ffmpeg.org",
    ),
    cc(
        "blender",
        "Blender 5.x",
        "CLI nền: blender -b -P script.py (như FFmpeg)",
        "GPL",
        "0",
        "có",
        "https://www.blender.org",
    ),
    cc(
        "blender_mcp",
        "Blender MCP (ahujasid)",
        "MCP cho phiên làm tay; không dùng trong dây chuyền tự động",
        "GPL-3.0 từ v2.4",
        "0",
        "có",
        "https://github.com/ahujasid/blender-mcp",
    ),
    cc(
        "unreal",
        "Unreal Engine 5",
        "Python + Movie Render Queue (giai đoạn sau)",
        "EULA Epic",
        "0 cho phim tuyến tính (kiểm lại EULA)",
        "có, cần GPU mạnh",
        "https://www.unrealengine.com/film-television",
    ),
    cc(
        "trellis2",
        "TRELLIS.2 (Microsoft)",
        "Python/ComfyUI, ảnh -> .glb PBR",
        "MIT",
        "0 (tự chạy)",
        "cần GPU ≥24GB, Linux",
        "https://huggingface.co/microsoft/TRELLIS.2-4B",
    ),
    cc(
        "hunyuan3d",
        "Hunyuan3D (Tencent)",
        "API Tencent Cloud hoặc tự chạy",
        "Tencent Community (cấm EU/UK/Hàn)",
        "~0,38 USD/mô hình (API)",
        "có",
        "https://huggingface.co/tencent/Hunyuan3D-2/blob/main/LICENSE",
    ),
    cc(
        "meshy",
        "Meshy API",
        "đã nối: ảnh tham chiếu -> mô hình .glb + gắn xương (sau cổng meshy)",
        "thương mại",
        "20-30 credit/mô hình, rig 5, animation 3/động tác",
        "không",
        "https://docs.meshy.ai/en/api/pricing",
    ),
    cc(
        "unirig",
        "UniRig (VAST)",
        "Python, rig + skin tự động",
        "kiểm giấy phép repo trước khi dùng",
        "0",
        "GPU ≥8GB",
        "https://github.com/VAST-AI-Research/UniRig",
    ),
    cc(
        "accurig",
        "AccuRIG (Reallusion)",
        "app rig tự động, xuất FBX",
        "miễn phí, điều khoản Reallusion",
        "0",
        "có (Windows)",
        "https://www.reallusion.com",
    ),
    cc(
        "kimodo",
        "Kimodo (NVIDIA)",
        "Python, text-to-motion",
        "code Apache-2.0; model SOMA: NVIDIA Open Model; SMPL-X: chỉ nghiên cứu",
        "0",
        "GPU ~17GB (hoặc <3GB khi bộ mã hóa chữ chạy CPU)",
        "https://github.com/nv-tlabs/kimodo",
    ),
    cc(
        "hy_motion",
        "HY-Motion 1.0 (Tencent)",
        "Python, text-to-motion",
        "Tencent Community (cấm EU/UK/Hàn)",
        "0",
        "GPU",
        "https://github.com/Tencent-Hunyuan/HY-Motion-1.0",
    ),
    cc(
        "gvhmr",
        "GVHMR",
        "video -> chuyển động (SMPL)",
        "kiểm giấy phép SMPL cho dùng thương mại",
        "0",
        "GPU",
        "https://github.com/zju3dv/GVHMR",
    ),
    cc(
        "rhubarb",
        "Rhubarb Lip Sync",
        "đã nối: khau-hinh, đóng gói thư mục rhubarb cạnh exe",
        "MIT",
        "0",
        "có",
        "https://github.com/DanielSWolf/rhubarb-lip-sync",
    ),
    cc(
        "audio2face",
        "NVIDIA Audio2Face",
        "SDK; plugin Maya/Unreal",
        "mã nguồn mở (kiểm giấy phép từng phần)",
        "0",
        "GPU NVIDIA",
        "https://developer.nvidia.com/blog/nvidia-open-sources-audio2face-animation-model",
    ),
    cc(
        "substance",
        "Adobe Substance 3D Painter",
        "xuất texture PBR; dùng tay hoặc qua Blender",
        "thương mại (thuê bao Adobe)",
        "thuê bao, kiểm giá Adobe",
        "có",
        "https://www.adobe.com/products/substance3d.html",
    ),
    cc(
        "houdini",
        "Houdini Indie",
        "Python (hou), VFX",
        "thương mại, giới hạn doanh thu",
        "299 USD/năm",
        "có",
        "https://www.sidefx.com/buy",
    ),
    cc(
        "davinci",
        "DaVinci Resolve Studio",
        "Python API (chỉ bản Studio từ 21.1)",
        "thương mại",
        "295 USD một lần",
        "có",
        "https://www.pugetsystems.com/blog/2026/09/10/how-davinci-resolve-free-v21-1-scripting-changes-affect-puget-bench/",
    ),
];

fn doc(da: &DuAn, rel: &str) -> Option<Value> {
    da.p(rel).ok().and_then(|p| doc_json(&p).ok())
}

/// Tìm Blender: `media.blender` trong cấu hình, cạnh file .exe (thư mục `blender/`), thư mục máy cục bộ
/// (`C:/NovelStudio_local/blender`, bản không cần cài), PATH, rồi nơi cài mặc định
/// trên Windows (`Program Files\Blender Foundation\Blender x.y`, bản mới nhất). Trả về lệnh + phiên bản nếu chạy được.
pub fn tim_blender(cfg: &CauHinh) -> Option<(String, String)> {
    let mut thu: Vec<String> = cfg.chung["media"]["blender"]
        .as_str()
        .map(String::from)
        .into_iter()
        .collect();
    let ten = format!("blender{}", std::env::consts::EXE_SUFFIX);
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        thu.push(d.join("blender").join(&ten).to_string_lossy().into_owned());
    }
    if let Some(d) = cfg.thu_muc_cuc_bo() {
        thu.push(d.join("blender").join(&ten).to_string_lossy().into_owned());
    }
    thu.push("blender".into());
    for goc in [
        "C:/Program Files/Blender Foundation",
        "D:/Program Files/Blender Foundation",
    ] {
        let mut ds: Vec<std::path::PathBuf> = std::fs::read_dir(goc)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join(&ten))
            .filter(|p| p.is_file())
            .collect();
        // "Blender 4.10" sau "Blender 4.9": so theo số phiên bản, không theo chữ.
        ds.sort_by_key(|p| {
            p.parent()
                .and_then(|x| x.file_name())
                .map(|x| {
                    x.to_string_lossy()
                        .split(|c: char| !c.is_ascii_digit())
                        .filter_map(|s| s.parse::<u64>().ok())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        thu.extend(
            ds.into_iter()
                .rev()
                .map(|p| p.to_string_lossy().into_owned()),
        );
    }
    thu.into_iter().find_map(|lenh| {
        let mut c = std::process::Command::new(&lenh);
        c.arg("--version").stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let ra = c.output().ok()?;
        let dong = String::from_utf8_lossy(&ra.stdout)
            .lines()
            .find(|l| l.trim_start().starts_with("Blender"))
            .unwrap_or("")
            .trim()
            .to_string();
        (ra.status.success() && !dong.is_empty()).then_some((lenh, dong))
    })
}

/// Trạng thái từng công đoạn của một dự án, đọc từ tệp kết quả (không chạy gì).
pub fn bang_tien_do(cfg: &CauHinh, da: &DuAn, do_blender: bool) -> Value {
    let kb = doc(da, CAC_BUOC[3].moc);
    let dien_anh_that = kb.as_ref().is_some_and(|k| {
        k["nguon_tao"] == "claude"
            && k["shots"]
                .as_array()
                .is_some_and(|s| !s.is_empty() && s.iter().all(|x| x["dien_anh"].is_object()))
    });
    let hinh = doc(da, CAC_BUOC[4].moc);
    let hinh_that = hinh.as_ref().is_some_and(|h| h["nguon_tao"] != "gia_lap");
    let render = doc(da, CAC_BUOC[6].moc);
    let qa = doc(da, crate::qa_phim::REL_BAO_CAO);
    let xb = doc(da, CAC_BUOC[8].moc);
    let blender = if do_blender { tim_blender(cfg) } else { None };
    let animatic = doc(da, crate::dung_3d::REL_KET_QUA);
    let phu = doc(da, crate::phu_phong_cach::REL_KET_QUA);
    let tt = |ma: &str| -> (&'static str, String) {
        match ma {
            "storyboard" => match (&kb, dien_anh_that, hinh_that) {
                (None, _, _) => ("chua_chay", "chưa có kịch bản".into()),
                (Some(_), true, true) => (
                    "xong",
                    "shot list có ngôn ngữ điện ảnh (Claude) + keyframe thật".into(),
                ),
                (Some(_), true, false) => (
                    "mot_phan",
                    "có ngôn ngữ điện ảnh; keyframe còn giả lập".into(),
                ),
                _ => (
                    "gia_lap",
                    "kịch bản giả lập: chưa có quyết định đạo diễn".into(),
                ),
            },
            "animatic" if animatic.is_some() => (
                "mot_phan",
                "animatic 3D (Blender) đã render: xem từng shot ở bảng QA bên dưới".into(),
            ),
            "compositing"
                if render.as_ref().is_none_or(|r| r["nguon_tao"] != "that") && phu.is_some() =>
            {
                (
                    "mot_phan",
                    format!(
                        "{} shot đã phủ phong cách AI lên animatic; bấm Dựng phim để thay khối bằng clip đã phủ",
                        phu.as_ref()
                            .and_then(|p| p["shots"].as_array())
                            .map_or(0, Vec::len)
                    ),
                )
            }
            "animatic" | "compositing" => match &render {
                Some(r) if r["nguon_tao"] == "that" => ("xong", "đã dựng từ phần thật (2D)".into()),
                Some(_) => ("gia_lap", "đã dựng nhưng còn phần giả lập".into()),
                None => ("chua_chay", "chưa dựng phim (bước 7)".into()),
            },
            "rigging" | "animation" => {
                let shots = animatic
                    .as_ref()
                    .and_then(|a| a["shots"].as_array().cloned())
                    .unwrap_or_default();
                let gom = |k: &str| -> Vec<String> {
                    let mut v: Vec<String> = shots
                        .iter()
                        .flat_map(|s| s[k].as_array().cloned().unwrap_or_default())
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect();
                    v.sort();
                    v.dedup();
                    v
                };
                let (dong_tac, khau) = (gom("dong_tac"), gom("khau_hinh"));
                if ma == "rigging" {
                    if dong_tac.is_empty() {
                        (
                            "chua_co",
                            "chưa có nhân vật có xương: tạo mô hình qua Meshy (tự gắn xương) hoặc dùng tệp .glb có xương".into(),
                        )
                    } else {
                        (
                            "mot_phan",
                            format!(
                                "nhân vật có xương đang chạy động tác: {}",
                                dong_tac.join("; ")
                            ),
                        )
                    }
                } else if khau.is_empty() && dong_tac.is_empty() {
                    (
                        "chua_co",
                        "chưa có diễn hoạt: bấm \"Khẩu hình\" (Rhubarb, 0 đồng) rồi dựng lại animatic".into(),
                    )
                } else {
                    (
                        "mot_phan",
                        format!(
                            "khẩu hình theo lời thoại: {}; động tác: {}. Diễn xuất thân/mặt chi tiết chưa có",
                            if khau.is_empty() {
                                "chưa".into()
                            } else {
                                khau.join(", ")
                            },
                            if dong_tac.is_empty() {
                                "chưa".into()
                            } else {
                                dong_tac.join("; ")
                            }
                        ),
                    )
                }
            }
            "modeling" => {
                let da_nap: std::collections::BTreeSet<String> = animatic
                    .as_ref()
                    .and_then(|a| a["shots"].as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|s| s["mo_hinh_3d"].as_array().cloned().unwrap_or_default())
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect();
                if da_nap.is_empty() {
                    (
                        "chua_co",
                        "chưa có mô hình 3D: bấm \"Tạo mô hình 3D\" (Meshy, cần khóa) hoặc ghi tệp .glb vào phim.nhan_vat.<tên>.mo_hinh_3d; animatic sẽ dùng thay khối".into(),
                    )
                } else {
                    (
                        "mot_phan",
                        format!(
                            "animatic đã dùng mô hình 3D của: {}; nhân vật khác vẫn là khối",
                            da_nap.into_iter().collect::<Vec<_>>().join(", ")
                        ),
                    )
                }
            }
            "concept_art" => match doc(da, &format!("{}/muc_luc.json", crate::bible_phim::THU_MUC))
            {
                Some(m) => (
                    "mot_phan",
                    format!(
                        "Bible đã có; ảnh tham chiếu theo Bible chưa làm ({} mục cần bổ sung)",
                        m["bible"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|b| b["so_muc_can_bo_sung"].as_u64().unwrap_or(0))
                            .sum::<u64>()
                    ),
                ),
                None => (
                    "chua_chay",
                    "chưa dựng Bible (lệnh bible-phim hoặc bước 8)".into(),
                ),
            },
            "layout" | "lighting" | "rendering" => match (&animatic, &blender) {
                (Some(a), _) => (
                    "mot_phan",
                    format!(
                        "animatic 3D đã render ({} shot, {}); nhân vật chưa có mô hình .glb là khối thay thế",
                        a["shots"].as_array().map_or(0, Vec::len),
                        a["blender"].as_str().unwrap_or("Blender")
                    ),
                ),
                (None, Some((_, ver))) => (
                    "san_sang_cong_cu",
                    format!(
                        "{ver} đã có trên máy: bấm \"Dựng 3D\" (lệnh dung-3d) để render animatic"
                    ),
                ),
                (None, None) => (
                    "chua_co_cong_cu",
                    "chưa thấy Blender (cài Blender rồi ghi media.blender nếu không ở PATH)".into(),
                ),
            },
            "final_cut" => match (&qa, &xb) {
                (_, Some(x)) if x["ket_luan"]["dat"] == true => {
                    ("xong", "cổng xuất bản đạt (mọi shot đã duyệt)".into())
                }
                (Some(q), _) => (
                    "dang_duyet",
                    format!(
                        "QA shot: {}",
                        q["dem"]
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(k, n)| format!("{n} {}", k.replace('_', " ")))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ),
                _ => ("chua_chay", "chưa QA shot (bước 8)".into()),
            },
            _ => ("chua_co", "chưa có trong app".into()),
        }
    };
    let cong_doan: Vec<Value> = DAY_CHUYEN
        .iter()
        .map(|c| {
            let (t, ghi_chu) = tt(c.ma);
            json!({"ma": c.ma, "ten": c.ten, "dau_ra": c.dau_ra, "cong_cu": c.cong_cu, "giai_doan_lo_trinh": c.giai_doan,
                "trang_thai": t, "ghi_chu": ghi_chu})
        })
        .collect();
    json!({"project_id": da.project_id, "cong_doan": cong_doan,
        "blender": blender.map(|(l, v)| json!({"lenh": l, "phien_ban": v}))})
}

/// Toàn bộ mô hình hãng phim (không phụ thuộc dự án).
pub fn mo_hinh() -> Value {
    json!({
        "hoi_dong_san_xuat": HOI_DONG_SAN_XUAT.iter().map(|v| json!({"ma": v.ma, "ten": v.ten, "bo_phan": v.bo_phan,
            "viec": v.viec, "trong_app": v.trong_app, "hien_trang": v.hien_trang})).collect::<Vec<_>>(),
        "day_chuyen": DAY_CHUYEN.iter().map(|c| json!({"ma": c.ma, "ten": c.ten, "dau_ra": c.dau_ra, "cong_cu": c.cong_cu,
            "giai_doan_lo_trinh": c.giai_doan})).collect::<Vec<_>>(),
        "cong_cu": CONG_CU.iter().map(|c| json!({"ma": c.ma, "ten": c.ten, "tich_hop": c.tich_hop, "giay_phep": c.giay_phep,
            "chi_phi": c.chi_phi, "chay_local": c.chay_local, "nguon": c.nguon})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn ma_khong_trung_va_cong_cu_deu_co_trong_danh_muc() {
        let ma: BTreeSet<&str> = HOI_DONG_SAN_XUAT.iter().map(|v| v.ma).collect();
        assert_eq!(ma.len(), HOI_DONG_SAN_XUAT.len());
        let cc: BTreeSet<&str> = CONG_CU.iter().map(|c| c.ma).collect();
        assert_eq!(cc.len(), CONG_CU.len());
        for c in &DAY_CHUYEN {
            for x in c.cong_cu {
                assert!(cc.contains(x), "{} dùng công cụ lạ {x}", c.ma);
            }
        }
        for v in &HOI_DONG_SAN_XUAT {
            assert!(["co", "ban_2d", "chua"].contains(&v.hien_trang));
            // Vai đã có (hoặc có bản 2D) phải chỉ ra phần nào trong app đảm nhận.
            assert!(
                v.hien_trang == "chua" || !v.trong_app.is_empty(),
                "{}",
                v.ma
            );
        }
    }

    #[test]
    fn du_14_cong_doan_dung_thu_tu() {
        let ma: Vec<&str> = DAY_CHUYEN.iter().map(|c| c.ma).collect();
        assert_eq!(ma.first(), Some(&"concept_art"));
        assert_eq!(ma.last(), Some(&"final_cut"));
        assert_eq!(ma.len(), 14);
    }
}

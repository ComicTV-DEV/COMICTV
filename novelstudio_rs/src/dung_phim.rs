//! Dựng phim bằng FFmpeg từ timeline JSON (chuyển từ wf6_dung_phim.py) và QC kỹ thuật (qc_ky_thuat.py).
//!
//! Ảnh tĩnh -> Ken Burns, clip chuẩn hóa khung/fps, chữ tiêu đề, chuyển cảnh xfade, lời đọc + nhạc nền có
//! ducking, loudnorm, phụ đề SRT đốt vào hình, xuất 16:9 và 9:16 (nền mờ), thumbnail, render manifest.
//! Lệnh FFmpeg chạy trong thư mục tạm với tên file tương đối để khỏi phải thoát dấu ':' của ổ đĩa Windows.

use crate::cau_hinh::CauHinh;
use crate::du_an::DuAn;
use crate::duong_dan::{bam_tep, giai_quyet};
use crate::loi::{KetQua, Loi};
use crate::tien_ich::{bay_gio_utc, ghi_json_nguyen_tu, json_on_dinh, sha256_bytes, tao_slug};
use regex::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const CHUYEN_DONG: [&str; 5] = ["tinh", "zoom_in", "zoom_out", "pan_trai", "pan_phai"];

fn kieu_chuyen_canh(ten: &str) -> Option<Option<&'static str>> {
    Some(match ten {
        "cat" => None,
        "fade" => Some("fade"),
        "mo_dan" => Some("dissolve"),
        "truot_trai" => Some("slideleft"),
        "truot_phai" => Some("slideright"),
        "tron" => Some("circleopen"),
        _ => return None,
    })
}

/// Font chữ: theo cấu hình, nếu không có thì thử font hệ thống phổ biến.
pub fn tim_font(cfg: &CauHinh) -> KetQua<PathBuf> {
    let mut thu: Vec<PathBuf> = cfg.media("font").map(PathBuf::from).into_iter().collect();
    thu.extend(
        [
            "C:/Windows/Fonts/arial.ttf",
            "C:/Windows/Fonts/segoeui.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
        ]
        .map(PathBuf::from),
    );
    thu.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        Loi::DungPhim(
            "không tìm thấy font chữ: đặt media.font trong 01_cau_hinh/cau_hinh.json".into(),
        )
    })
}

/// Đường dẫn font viết cho filtergraph FFmpeg.
pub(crate) fn font_filter(font: &Path) -> String {
    format!(
        "fontfile='{}'",
        font.to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:")
    )
}

#[derive(Debug, Clone)]
pub struct CongCu {
    pub ffmpeg: String,
    pub ffprobe: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ThongTinVideo {
    pub thoi_luong: f64,
    pub co_video: bool,
    pub co_am_thanh: bool,
    pub rong: Option<u64>,
    pub cao: Option<u64>,
    pub fps: Option<f64>,
    pub codec_video: Option<String>,
    pub codec_am_thanh: Option<String>,
    pub kich_thuoc_byte: u64,
}

impl CongCu {
    /// ffmpeg/ffprobe: cấu hình -> cạnh file .exe -> PATH.
    pub fn tim(cfg: &CauHinh) -> KetQua<Self> {
        let canh_exe = |ten: &str| {
            std::env::current_exe().ok().and_then(|e| {
                e.parent()
                    .map(|d| d.join(format!("{ten}{}", std::env::consts::EXE_SUFFIX)))
            })
        };
        let chon = |ten: &str| -> String {
            if let Some(p) = cfg.media(ten).filter(|p| Path::new(p).is_file()) {
                return p;
            }
            if let Some(p) = canh_exe(ten).filter(|p| p.is_file()) {
                return p.to_string_lossy().into();
            }
            cfg.media(ten).unwrap_or_else(|| ten.into())
        };
        let cc = Self {
            ffmpeg: chon("ffmpeg"),
            ffprobe: chon("ffprobe"),
        };
        cc.phien_ban().map_err(|_| {
            Loi::FFmpeg(format!(
                "không chạy được '{}'. Cài FFmpeg: mở PowerShell gõ  winget install Gyan.FFmpeg  rồi mở lại app.",
                cc.ffmpeg
            ))
        })?;
        Ok(cc)
    }

    /// Chạy lệnh, lỗi kèm 1500 ký tự cuối stderr. Trên Windows không bật cửa sổ console.
    pub fn chay(
        &self,
        chuong_trinh: &str,
        args: &[String],
        cwd: Option<&Path>,
        gioi_han: Duration,
    ) -> KetQua<(String, String)> {
        let mut c = Command::new(chuong_trinh);
        c.args(args).stdin(std::process::Stdio::null());
        if let Some(d) = cwd {
            c.current_dir(d);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut con = c
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| Loi::FFmpeg(format!("không chạy được {chuong_trinh}: {e}")))?;
        // Đọc stdout/stderr ở luồng riêng để không kẹt khi bộ đệm đầy.
        let mut so = con.stdout.take().expect("piped");
        let mut se = con.stderr.take().expect("piped");
        let t_out = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = std::io::Read::read_to_end(&mut so, &mut b);
            b
        });
        let t_err = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = std::io::Read::read_to_end(&mut se, &mut b);
            b
        });
        let bat_dau = Instant::now();
        let tt = loop {
            if let Some(s) = con.try_wait()? {
                break s;
            }
            if bat_dau.elapsed() > gioi_han {
                let _ = con.kill();
                return Err(Loi::FFmpeg(format!(
                    "quá {}s: {chuong_trinh} {}",
                    gioi_han.as_secs(),
                    args.iter().take(6).cloned().collect::<Vec<_>>().join(" ")
                )));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let out = String::from_utf8_lossy(&t_out.join().unwrap_or_default()).into_owned();
        let err = String::from_utf8_lossy(&t_err.join().unwrap_or_default()).into_owned();
        if !tt.success() {
            let duoi: String = err
                .chars()
                .rev()
                .take(1500)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            return Err(Loi::FFmpeg(format!(
                "lệnh lỗi ({tt}): {} {}\n{duoi}",
                chuong_trinh,
                args.iter().take(8).cloned().collect::<Vec<_>>().join(" ")
            )));
        }
        Ok((out, err))
    }

    pub fn ff(&self, args: &[String], cwd: Option<&Path>) -> KetQua<(String, String)> {
        let mut a: Vec<String> = ["-y", "-hide_banner", "-loglevel", "error"]
            .map(String::from)
            .to_vec();
        a.extend_from_slice(args);
        self.chay(&self.ffmpeg, &a, cwd, Duration::from_secs(3600))
    }

    pub fn phien_ban(&self) -> KetQua<String> {
        let (o, _) = self.chay(
            &self.ffmpeg,
            &["-version".into()],
            None,
            Duration::from_secs(30),
        )?;
        Ok(o.lines().next().unwrap_or("?").to_string())
    }

    pub fn thong_tin(&self, p: &Path) -> KetQua<ThongTinVideo> {
        let args: Vec<String> = [
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ]
        .map(String::from)
        .into_iter()
        .chain([p.to_string_lossy().into_owned()])
        .collect();
        let (o, _) = self.chay(&self.ffprobe, &args, None, Duration::from_secs(120))?;
        let d: Value = serde_json::from_str(&o)?;
        let streams = d["streams"].as_array().cloned().unwrap_or_default();
        let v = streams.iter().find(|s| s["codec_type"] == "video");
        let a = streams.iter().find(|s| s["codec_type"] == "audio");
        let fps = v.and_then(|v| v["r_frame_rate"].as_str()).and_then(|r| {
            let (t, m) = r.split_once('/')?;
            let (t, m): (f64, f64) = (t.parse().ok()?, m.parse().ok()?);
            (m != 0.0).then(|| (t / m * 1000.0).round() / 1000.0)
        });
        let so = |x: &Value| x.as_str().and_then(|s| s.parse::<f64>().ok());
        Ok(ThongTinVideo {
            thoi_luong: so(&d["format"]["duration"]).unwrap_or(0.0),
            co_video: v.is_some(),
            co_am_thanh: a.is_some(),
            rong: v.and_then(|v| v["width"].as_u64()),
            cao: v.and_then(|v| v["height"].as_u64()),
            fps,
            codec_video: v.and_then(|v| v["codec_name"].as_str().map(String::from)),
            codec_am_thanh: a.and_then(|a| a["codec_name"].as_str().map(String::from)),
            kich_thuoc_byte: so(&d["format"]["size"]).unwrap_or(0.0) as u64,
        })
    }
}

/// [(bắt đầu, kết thúc, câu)] -> nội dung SRT.
pub fn tao_srt(cau: &[(f64, f64, String)]) -> String {
    let tg = |s: f64| {
        let ms = (s * 1000.0).round().max(0.0) as u64;
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    };
    cau.iter()
        .enumerate()
        .map(|(i, (a, b, t))| format!("{}\n{} --> {}\n{}\n", i + 1, tg(*a), tg(*b), t))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn kiem_timeline(tl: &Value) -> Vec<String> {
    let mut loi = vec![];
    for k in ["project_id", "ten", "khung", "shots"] {
        if tl.get(k).is_none() {
            loi.push(format!("thiếu '{k}'"));
        }
    }
    if !loi.is_empty() {
        return loi;
    }
    let shots = tl["shots"].as_array().cloned().unwrap_or_default();
    if shots.is_empty() {
        loi.push("timeline không có shot".into());
    }
    for (i, s) in shots.iter().enumerate() {
        for k in ["ma_shot", "nguon", "loai", "thoi_luong"] {
            if s.get(k).is_none() {
                loi.push(format!("shots[{i}] thiếu '{k}'"));
            }
        }
        if !matches!(s["loai"].as_str(), Some("anh" | "video")) {
            loi.push(format!("shots[{i}].loai phải là anh|video"));
        }
        if !s["thoi_luong"]
            .as_f64()
            .is_some_and(|d| d > 0.0 && d.is_finite())
        {
            loi.push(format!("shots[{i}].thoi_luong phải > 0"));
        }
        if !CHUYEN_DONG.contains(&s["chuyen_dong"].as_str().unwrap_or("tinh")) {
            loi.push(format!("shots[{i}].chuyen_dong lạ"));
        }
        if kieu_chuyen_canh(s["chuyen_canh"].as_str().unwrap_or("cat")).is_none() {
            loi.push(format!("shots[{i}].chuyen_canh lạ"));
        }
    }
    let k = &tl["khung"];
    if !(k["rong"]
        .as_u64()
        .is_some_and(|w| (16..=7680).contains(&w) && w % 2 == 0)
        && k["cao"]
            .as_u64()
            .is_some_and(|h| (16..=7680).contains(&h) && h % 2 == 0))
    {
        loi.push("khung.rong/cao phải là số chẵn 16-7680".into());
    }
    loi
}

pub struct BoDungPhim<'a> {
    da: &'a DuAn,
    cfg: &'a CauHinh,
    cc: &'a CongCu,
    tl: Value,
    rong: u64,
    cao: u64,
    fps: u64,
    font: PathBuf,
    rel_ra: String,
    ra: PathBuf,
    tam: PathBuf,
    dau_vao: Vec<Value>,
    filtergraph: serde_json::Map<String, Value>,
}

fn s(x: impl ToString) -> String {
    x.to_string()
}

impl<'a> BoDungPhim<'a> {
    pub fn new(da: &'a DuAn, cfg: &'a CauHinh, cc: &'a CongCu, tl: Value) -> KetQua<Self> {
        let mut loi = kiem_timeline(&tl);
        if tl["project_id"] != da.project_id.as_str() {
            loi.push(format!(
                "timeline thuộc dự án {}, không phải {}",
                tl["project_id"], da.project_id
            ));
        }
        if !loi.is_empty() {
            return Err(Loi::DungPhim(format!(
                "timeline không hợp lệ: {}",
                loi.join("; ")
            )));
        }
        let ten = tao_slug(tl["ten"].as_str().unwrap_or(""));
        let ten = if ten.is_empty() {
            "ban_dung".into()
        } else {
            ten
        };
        let rel_ra = format!("12_dung_phim_va_render/{ten}");
        let ra = da.p(&rel_ra)?;
        Ok(Self {
            rong: tl["khung"]["rong"].as_u64().unwrap_or(1920),
            cao: tl["khung"]["cao"].as_u64().unwrap_or(1080),
            fps: tl["khung"]["fps"].as_u64().unwrap_or(24).clamp(1, 120),
            font: tim_font(cfg)?,
            tam: ra.join("_tam"),
            ra,
            rel_ra,
            da,
            cfg,
            cc,
            tl,
            dau_vao: vec![],
            filtergraph: Default::default(),
        })
    }

    fn nguon(&mut self, rel: &str) -> KetQua<PathBuf> {
        let (goc, r) = match rel.strip_prefix("@thu_vien/") {
            Some(r) => (self.cfg.duong_dan("thu_vien"), r),
            None => (self.da.thu_muc.clone(), rel),
        };
        let p = giai_quyet(&goc, r, true)?;
        let h = bam_tep(&goc, r, false)?;
        let muc = json!({"duong_dan": rel, "sha256": h.sha256, "size": h.size});
        if !self.dau_vao.contains(&muc) {
            self.dau_vao.push(muc);
        }
        Ok(p)
    }

    fn shot(&mut self, i: usize, sh: &Value) -> KetQua<(PathBuf, f64)> {
        let ten_ra = format!("shot_{i:03}.mp4");
        let d = sh["thoi_luong"].as_f64().unwrap_or(1.0);
        let (w, h, f) = (self.rong, self.cao, self.fps);
        let so_khung = ((d * f as f64).round() as u64).max(1);
        let mut vf = vec![];
        let nguon = self
            .nguon(sh["nguon"].as_str().unwrap_or(""))?
            .to_string_lossy()
            .into_owned();
        let dau: Vec<String> = if sh["loai"] == "anh" {
            let (mut z, mut x, y) = (s("1"), s("iw/2-(iw/zoom/2)"), "ih/2-(ih/zoom/2)");
            match sh["chuyen_dong"].as_str().unwrap_or("tinh") {
                "zoom_in" => z = format!("1+0.12*on/{so_khung}"),
                "zoom_out" => z = format!("1.12-0.12*on/{so_khung}"),
                "pan_trai" => (z, x) = (s("1.12"), format!("(iw-iw/zoom)*(1-on/{so_khung})")),
                "pan_phai" => (z, x) = (s("1.12"), format!("(iw-iw/zoom)*on/{so_khung}")),
                _ => {}
            }
            vf.push(format!(
                "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}",
                w * 2,
                h * 2,
                w * 2,
                h * 2
            ));
            vf.push(format!(
                "zoompan=z='{z}':x='{x}':y='{y}':d=1:s={w}x{h}:fps={f}"
            ));
            vec![
                s("-framerate"),
                s(f),
                s("-loop"),
                s("1"),
                s("-t"),
                format!("{d:.3}"),
                s("-i"),
                nguon,
            ]
        } else {
            // Clip ngắn hơn shot (lời đọc dài): giữ khung cuối cho đủ độ dài, không cắt hụt hình.
            vf.push(format!("tpad=stop_mode=clone:stop_duration={d:.3}"));
            vf.push(format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps={f}"
            ));
            vec![s("-t"), format!("{d:.3}"), s("-i"), nguon]
        };
        if let Some(chu) = sh["chu"].as_str().filter(|c| !c.trim().is_empty()) {
            let tep = format!("chu_{i:03}.txt");
            std::fs::write(self.tam.join(&tep), chu)?;
            vf.push(format!(
                "drawtext={}:textfile={tep}:fontcolor=white:fontsize={}:borderw=4:bordercolor=black@0.7:x=(w-text_w)/2:y=(h-text_h)/2",
                font_filter(&self.font),
                (h / 14).max(24)
            ));
        }
        vf.push(s("format=yuv420p"));
        let fg = vf.join(",");
        self.filtergraph.insert(format!("shot_{i:03}"), json!(fg));
        let mut a = dau;
        a.extend([
            s("-vf"),
            fg,
            s("-frames:v"),
            s(so_khung),
            s("-an"),
            s("-c:v"),
            s("libx264"),
            s("-preset"),
            s("veryfast"),
            s("-crf"),
            s("20"),
            s("-r"),
            s(f),
            ten_ra.clone(),
        ]);
        self.cc.ff(&a, Some(&self.tam))?;
        Ok((self.tam.join(ten_ra), d))
    }

    fn ghep(&mut self, cac_shot: &[(PathBuf, f64)]) -> KetQua<(PathBuf, f64)> {
        let ra = self.tam.join("video_sach.mp4");
        if cac_shot.len() == 1 {
            std::fs::copy(&cac_shot[0].0, &ra)?;
            return Ok((ra, cac_shot[0].1));
        }
        let shots = self.tl["shots"].as_array().cloned().unwrap_or_default();
        let mut a = vec![];
        for (p, _) in cac_shot {
            a.extend([
                s("-i"),
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ]);
        }
        let (mut fc, mut nhan, mut tong) = (vec![], s("[0:v]"), cac_shot[0].1);
        for i in 1..cac_shot.len() {
            let kieu =
                kieu_chuyen_canh(shots[i]["chuyen_canh"].as_str().unwrap_or("cat")).flatten();
            let t = match kieu {
                None => 1.0 / self.fps as f64,
                Some(_) => shots[i]["thoi_luong_chuyen"].as_f64().unwrap_or(0.5),
            };
            let offset = tong - t;
            let ra_nhan = format!("[v{i}]");
            fc.push(format!(
                "{nhan}[{i}:v]xfade=transition={}:duration={t:.4}:offset={offset:.4}{ra_nhan}",
                kieu.unwrap_or("fade")
            ));
            nhan = ra_nhan;
            tong = offset + cac_shot[i].1;
        }
        let fg = fc.join(";");
        self.filtergraph.insert(s("ghep"), json!(fg));
        a.extend([
            s("-filter_complex"),
            fg,
            s("-map"),
            nhan,
            s("-c:v"),
            s("libx264"),
            s("-preset"),
            s("veryfast"),
            s("-crf"),
            s("20"),
            s("-pix_fmt"),
            s("yuv420p"),
            s("video_sach.mp4"),
        ]);
        self.cc.ff(&a, Some(&self.tam))?;
        Ok((ra, tong))
    }

    fn am_thanh(&mut self, t: f64) -> KetQua<PathBuf> {
        let at = self.tl["am_thanh"].clone();
        let ln = self.cfg.chung["media"]["loudnorm"].clone();
        let gt = |k: &str, md: f64| ln[k].as_f64().unwrap_or(md);
        let loudnorm = format!(
            "loudnorm=I={}:TP={}:LRA={}",
            gt("I", -14.0),
            gt("TP", -1.5),
            gt("LRA", 11.0)
        );
        let vol = at["am_luong_nhac"].as_f64().unwrap_or(0.35);
        let tat_dan = format!("afade=t=out:st={:.3}:d=2", (t - 2.0).max(0.0));
        let (loi_doc, nhac) = (
            at["loi_doc"].as_str().map(String::from),
            at["nhac"].as_str().map(String::from),
        );
        let mut a = vec![];
        if let Some(r) = &loi_doc {
            a.extend([s("-i"), self.nguon(r)?.to_string_lossy().into_owned()]);
        }
        if let Some(r) = &nhac {
            a.extend([
                s("-stream_loop"),
                s("-1"),
                s("-i"),
                self.nguon(r)?.to_string_lossy().into_owned(),
            ]);
        }
        let fc: Vec<String> = match (loi_doc.is_some(), nhac.is_some()) {
            (true, true) => vec![
                format!("[0:a]aresample=48000,apad,atrim=0:{t:.3},asplit=2[v1][v2]"),
                format!("[1:a]aresample=48000,atrim=0:{t:.3},volume={vol},{tat_dan}[m]"),
                s("[m][v1]sidechaincompress=threshold=0.03:ratio=10:attack=15:release=350[d]"),
                format!("[v2][d]amix=inputs=2:duration=first:normalize=0,{loudnorm}[a]"),
            ],
            (false, true) => vec![format!(
                "[0:a]aresample=48000,atrim=0:{t:.3},volume={vol},{tat_dan},{loudnorm}[a]"
            )],
            (true, false) => vec![format!(
                "[0:a]aresample=48000,apad,atrim=0:{t:.3},{loudnorm}[a]"
            )],
            (false, false) => {
                a = vec![
                    s("-f"),
                    s("lavfi"),
                    s("-t"),
                    format!("{t:.3}"),
                    s("-i"),
                    s("anullsrc=r=48000:cl=stereo"),
                ];
                vec![s("[0:a]anull[a]")]
            }
        };
        let fg = fc.join(";");
        self.filtergraph.insert(s("am_thanh"), json!(fg));
        a.extend([
            s("-filter_complex"),
            fg,
            s("-map"),
            s("[a]"),
            s("-t"),
            format!("{t:.3}"),
            s("-c:a"),
            s("aac"),
            s("-b:a"),
            s("192k"),
            s("-ar"),
            s("48000"),
            s("am_thanh.m4a"),
        ]);
        self.cc.ff(&a, Some(&self.tam))?;
        Ok(self.tam.join("am_thanh.m4a"))
    }

    fn xuat(&mut self, khung: &str) -> KetQua<PathBuf> {
        let ten_ra = format!(
            "{}_{khung}.mp4",
            tao_slug(self.tl["ten"].as_str().unwrap_or("ban_dung"))
        );
        let ra = self.ra.join(&ten_ra);
        let mut vf = vec![];
        if khung == "9_16" {
            vf.push(s("split=2[a][b];[a]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=20:5[nen];[b]scale=1080:-2[tren];[nen][tren]overlay=(W-w)/2:(H-h)/2"));
        }
        if let Some(pd) = self.tl["phu_de"].as_str().map(String::from) {
            std::fs::copy(self.nguon(&pd)?, self.tam.join("phu_de.srt"))?;
            let (co, le) = if khung == "9_16" { (11, 40) } else { (20, 40) }; // MarginV theo PlayResY=288 của libass
            vf.push(format!("subtitles=phu_de.srt:force_style='FontName=Arial,FontSize={co},Outline=2,Shadow=0,MarginV={le}'"));
        }
        let mut a = vec![s("-i"), s("video_sach.mp4"), s("-i"), s("am_thanh.m4a")];
        if vf.is_empty() {
            a.extend([s("-map"), s("0:v")]);
        } else {
            let fg = format!("[0:v]{}[v]", vf.join(","));
            self.filtergraph.insert(format!("xuat_{khung}"), json!(fg));
            a.extend([s("-filter_complex"), fg, s("-map"), s("[v]")]);
        }
        a.extend([
            s("-map"),
            s("1:a"),
            s("-c:v"),
            s("libx264"),
            s("-preset"),
            s("medium"),
            s("-crf"),
            s("19"),
            s("-pix_fmt"),
            s("yuv420p"),
            s("-c:a"),
            s("copy"),
            s("-movflags"),
            s("+faststart"),
            s("-shortest"),
            format!("../{ten_ra}"),
        ]);
        self.cc.ff(&a, Some(&self.tam))?;
        Ok(ra)
    }

    /// Dựng toàn bộ, ghi render_manifest.json. Trả manifest.
    pub fn dung(mut self) -> KetQua<Value> {
        let bat_dau = Instant::now();
        if self.tam.is_dir() {
            std::fs::remove_dir_all(&self.tam)?;
        }
        std::fs::create_dir_all(&self.tam)?;
        let shots = self.tl["shots"].as_array().cloned().unwrap_or_default();
        let cac_shot = shots
            .iter()
            .enumerate()
            .map(|(i, sh)| self.shot(i, sh))
            .collect::<KetQua<Vec<_>>>()?;
        let (_, t) = self.ghep(&cac_shot)?;
        self.am_thanh(t)?;
        let khung: Vec<String> = self.tl["xuat"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_else(|| vec![s("16_9")]);
        let mut dau_ra = vec![];
        for k in &khung {
            if k != "16_9" && k != "9_16" {
                return Err(Loi::DungPhim(format!("khung xuất lạ: {k}")));
            }
            dau_ra.push(self.xuat(k)?);
        }
        let thumb = self.ra.join("thumbnail.jpg");
        self.cc.ff(
            &[
                s("-ss"),
                format!("{:.3}", t * 0.3),
                s("-i"),
                dau_ra[0].to_string_lossy().into_owned(),
                s("-frames:v"),
                s("1"),
                s("-q:v"),
                s("2"),
                thumb.to_string_lossy().into_owned(),
            ],
            None,
        )?;
        dau_ra.push(thumb);
        let mut ket_qua = vec![];
        for p in &dau_ra {
            let rel = self.da.rel(p)?;
            let h = bam_tep(&self.da.thu_muc, &rel, false)?;
            let mut m = json!({"duong_dan": rel, "sha256": h.sha256, "size": h.size});
            if p.extension().is_some_and(|e| e == "mp4") {
                m["thong_so"] = serde_json::to_value(self.cc.thong_tin(p)?)?;
            }
            ket_qua.push(m);
        }
        let manifest = json!({
            "loai": "render_manifest", "project_id": self.da.project_id, "ten": self.tl["ten"],
            "tao_luc": bay_gio_utc(), "giay_render": (bat_dau.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            "timeline_sha256": sha256_bytes(&json_on_dinh(&self.tl)),
            "nguon_tao": self.tl["nguon_tao"].as_str().unwrap_or("khong_ro"),
            "nguon_thanh_phan": self.tl["nguon_thanh_phan"], "phan_gia_lap": self.tl["phan_gia_lap"],
            "thoi_luong_giay": (t * 1000.0).round() / 1000.0, "khung": self.tl["khung"],
            "cong_cu": {"ffmpeg": self.cc.phien_ban()?},
            "dau_vao": self.dau_vao, "dau_ra": ket_qua, "filtergraph": self.filtergraph,
        });
        ghi_json_nguyen_tu(&self.ra.join("render_manifest.json"), &manifest)?;
        let _ = std::fs::remove_dir_all(&self.tam);
        Ok(manifest)
    }

    pub fn rel_ra(&self) -> &str {
        &self.rel_ra
    }
}

// ------------------------------------------------------------------ QC kỹ thuật

#[derive(Debug, Clone, serde::Serialize)]
pub struct PhanTich {
    #[serde(flatten)]
    pub tt: ThongTinVideo,
    pub khung_den: Vec<(f64, f64)>,
    pub dung_hinh: Vec<f64>,
    pub im_lang: Vec<f64>,
    pub max_volume_db: Option<f64>,
    pub lufs: Option<f64>,
    pub dinh_dbfs: Option<f64>,
}

fn tim_so(err: &str, mau: &str) -> Vec<f64> {
    Regex::new(mau)
        .expect("regex cố định")
        .captures_iter(err)
        .filter_map(|c| c[1].parse().ok())
        .collect()
}

/// Một lượt ffmpeg: blackdetect + freezedetect (video), silencedetect + volumedetect + ebur128 (âm thanh).
pub fn phan_tich(cc: &CongCu, p: &Path) -> KetQua<PhanTich> {
    let tt = cc.thong_tin(p)?;
    let mut a = vec![
        s("-hide_banner"),
        s("-nostats"),
        s("-i"),
        p.to_string_lossy().into_owned(),
    ];
    if tt.co_video {
        a.extend(
            [
                "-map",
                "0:v:0",
                "-vf",
                "blackdetect=d=0.5:pix_th=0.10,freezedetect=n=-60dB:d=2",
                "-f",
                "null",
                "-",
            ]
            .map(String::from),
        );
    }
    if tt.co_am_thanh {
        a.extend(
            [
                "-map",
                "0:a:0",
                "-af",
                "silencedetect=noise=-50dB:d=1,volumedetect,ebur128=peak=true",
                "-f",
                "null",
                "-",
            ]
            .map(String::from),
        );
    }
    let (_, err) = cc.chay(&cc.ffmpeg, &a, None, Duration::from_secs(3600))?;
    let so = r"(-?\d+(?:\.\d+)?)";
    let den_a = tim_so(&err, &format!("black_start:{so}"));
    let den_b = tim_so(&err, &format!("black_end:{so}"));
    Ok(PhanTich {
        khung_den: den_a.into_iter().zip(den_b).collect(),
        dung_hinh: tim_so(&err, &format!("freeze_duration: {so}")),
        im_lang: tim_so(&err, &format!("silence_duration: {so}")),
        max_volume_db: tim_so(&err, &format!("max_volume: {so} dB"))
            .last()
            .copied(),
        lufs: tim_so(&err, &format!(r"I:\s+{so} LUFS")).last().copied(),
        dinh_dbfs: tim_so(&err, &format!(r"Peak:\s+{so} dBFS")).last().copied(),
        tt,
    })
}

fn phieu(
    project_id: &str,
    doi_tuong: &str,
    muc_do: &str,
    loai: &str,
    mo_ta: String,
    thoi_diem: Option<f64>,
) -> Value {
    json!({"ma_loi": format!("loi_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]), "project_id": project_id,
        "doi_tuong": doi_tuong, "muc_do": muc_do, "loai": loai, "mo_ta": mo_ta, "thoi_diem_giay": thoi_diem,
        "bang_chung": null, "trang_thai": "MO", "nguon": "kiem_tra_tu_dong"})
}

#[derive(Debug, Default, Clone)]
pub struct KyVong {
    pub rong: Option<u64>,
    pub cao: Option<u64>,
    pub can_am_thanh: bool,
    pub thoi_luong: Option<f64>,
}

/// Trả (kết quả phân tích, danh sách phiếu lỗi). Ngưỡng lấy từ chinh_sach.qc_ky_thuat;
/// khi ngưỡng chưa DA_CHOT, phát hiện chỉ ở mức P2 và vẫn cần người xem.
pub fn kiem_tra_video(
    cc: &CongCu,
    p: &Path,
    project_id: &str,
    doi_tuong: &str,
    chinh_sach: &Value,
    kv: &KyVong,
) -> (Option<PhanTich>, Vec<Value>) {
    let pt = match phan_tich(cc, p) {
        Ok(pt) => pt,
        Err(e) => {
            let m: String = e.to_string().chars().take(300).collect();
            return (
                None,
                vec![phieu(
                    project_id,
                    doi_tuong,
                    "P0",
                    "ky_thuat",
                    format!("Không đọc được file: {m}"),
                    None,
                )],
            );
        }
    };
    let mut loi = vec![];
    if !pt.tt.co_video {
        loi.push(phieu(
            project_id,
            doi_tuong,
            "P0",
            "ky_thuat",
            "Thiếu luồng video".into(),
            None,
        ));
    }
    if pt.tt.thoi_luong <= 0.0 {
        loi.push(phieu(
            project_id,
            doi_tuong,
            "P0",
            "ky_thuat",
            "Thời lượng bằng 0".into(),
            None,
        ));
    }
    if kv.rong.is_some() && (pt.tt.rong, pt.tt.cao) != (kv.rong, kv.cao) {
        loi.push(phieu(
            project_id,
            doi_tuong,
            "P0",
            "ky_thuat",
            format!(
                "Sai độ phân giải {:?}x{:?}, cần {:?}x{:?}",
                pt.tt.rong, pt.tt.cao, kv.rong, kv.cao
            ),
            None,
        ));
    }
    if kv.can_am_thanh && !pt.tt.co_am_thanh {
        loi.push(phieu(
            project_id,
            doi_tuong,
            "P1",
            "am_thanh",
            "Thiếu luồng âm thanh".into(),
            None,
        ));
    }
    let ng = &chinh_sach["qc_ky_thuat"];
    let da_chot = ng["trang_thai"] == "DA_CHOT";
    let (muc, hau_to) = if da_chot {
        ("P1", "")
    } else {
        ("P2", " (ngưỡng đề xuất, chưa duyệt - cần người xem)")
    };
    if let Some(n) = ng["khung_den_toi_da_giay"].as_f64() {
        for (a, b) in &pt.khung_den {
            if b - a > n {
                loi.push(phieu(
                    project_id,
                    doi_tuong,
                    muc,
                    "ky_thuat",
                    format!("Khung đen {:.2}s ({a:.2}-{b:.2}){hau_to}", b - a),
                    Some(*a),
                ));
            }
        }
    }
    if let Some(n) = ng["dung_hinh_toi_da_giay"].as_f64() {
        for d in pt.dung_hinh.iter().filter(|d| **d > n) {
            loi.push(phieu(
                project_id,
                doi_tuong,
                muc,
                "hinh_anh",
                format!("Đứng hình {d:.2}s{hau_to}"),
                None,
            ));
        }
    }
    if let (Some(n), true) = (ng["im_lang_toi_da_giay"].as_f64(), pt.tt.co_am_thanh) {
        for d in pt.im_lang.iter().filter(|d| **d > n) {
            loi.push(phieu(
                project_id,
                doi_tuong,
                muc,
                "am_thanh",
                format!("Im lặng {d:.2}s{hau_to}"),
                None,
            ));
        }
    }
    if let (Some(n), Some(d)) = (ng["dinh_toi_da_dbfs"].as_f64(), pt.dinh_dbfs)
        && d > n
    {
        loi.push(phieu(
            project_id,
            doi_tuong,
            muc,
            "am_thanh",
            format!("Đỉnh âm {d:.2} dBFS > {n} (nguy cơ vỡ tiếng){hau_to}"),
            None,
        ));
    }
    if let (Some(mt), Some(ss), Some(l)) = (
        ng["lufs_muc_tieu"].as_f64(),
        ng["lufs_sai_so"].as_f64(),
        pt.lufs,
    ) && (l - mt).abs() > ss
    {
        loi.push(phieu(
            project_id,
            doi_tuong,
            muc,
            "am_thanh",
            format!("Độ to {l:.1} LUFS, mục tiêu {mt}±{ss}{hau_to}"),
            None,
        ));
    }
    if let (Some(kt), Some(n)) = (kv.thoi_luong, ng["lech_thoi_luong_toi_da_giay"].as_f64()) {
        let lech = (pt.tt.thoi_luong - kt).abs();
        if lech > n {
            loi.push(phieu(
                project_id,
                doi_tuong,
                muc,
                "ky_thuat",
                format!("Lệch thời lượng {lech:.2}s{hau_to}"),
                None,
            ));
        }
    }
    (Some(pt), loi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_va_kiem_timeline() {
        assert_eq!(
            tao_srt(&[(0.2, 3.7, "Xin chào".into()), (3661.5, 3662.0, "b".into())]),
            "1\n00:00:00,200 --> 00:00:03,700\nXin chào\n\n2\n01:01:01,500 --> 01:01:02,000\nb\n"
        );
        let mut tl = json!({"project_id": "NV001", "ten": "t", "khung": {"rong": 1920, "cao": 1080},
            "shots": [{"ma_shot": "S1", "nguon": "a.png", "loai": "anh", "thoi_luong": 2}]});
        assert!(kiem_timeline(&tl).is_empty());
        tl["shots"][0]["chuyen_canh"] = json!("bay");
        tl["shots"][0]["thoi_luong"] = json!(0);
        tl["khung"]["rong"] = json!(1921);
        assert_eq!(kiem_timeline(&tl).len(), 3);
    }
}

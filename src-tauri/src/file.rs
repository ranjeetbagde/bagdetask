use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Action { pub id: String, pub label: String }
#[derive(Serialize)]
pub struct Entry { pub name: String, #[serde(rename = "sizeKB")] pub size_kb: f64 }
#[derive(Serialize)]
pub struct Info {
    pub name: String, pub path: String, pub ext: String, pub kind: String,
    #[serde(rename = "realType")] pub real_type: Option<String>,
    #[serde(rename = "sizeMB")] pub size_mb: f64, pub actions: Vec<Action>,
    pub entries: Option<Vec<Entry>>, #[serde(rename = "entryCount")] pub entry_count: Option<usize>,
    pub preview: Option<String>, pub pages: Option<usize>, pub note: Option<String>,
}
pub fn kind_of(name: &str) -> &'static str {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "heif" | "avif" | "tif" | "tiff" => "image",
        "pdf" => "pdf",
        "zip" | "jar" | "apk" | "epub" => "zip",
        "docx" => "docx",
        "txt" | "md" | "log" | "csv" | "json" | "xml" | "ini" => "text",
        "doc" | "xls" | "ppt" | "odt" => "legacy-office",
        _ => "unknown",
    }
}
pub fn sniff(buf: &[u8]) -> Option<&'static str> {
    if buf.len() >= 2 && buf[0] == 0x50 && buf[1] == 0x4b { return Some("zip"); }
    if buf.starts_with(b"%PDF") { return Some("pdf"); }
    if buf.len() >= 2 && buf[0] == 0xff && buf[1] == 0xd8 { return Some("jpeg"); }
    if buf.len() > 4 && &buf[1..4] == b"PNG" { return Some("png"); }
    if buf.len() > 12 {
        let brand = String::from_utf8_lossy(&buf[4..12]);
        if brand.contains("ftyphei") || brand.contains("ftypmif") { return Some("heic"); }
    }
    None
}
fn act(id: &str, label: &str) -> Action { Action { id: id.into(), label: label.into() } }

pub fn inspect(path_str: &str) -> Result<Info, String> {
    let path = Path::new(path_str);
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
    let mut head = [0u8; 64];
    if let Ok(mut f) = std::fs::File::open(path) { let _ = f.read(&mut head); }
    let kind = kind_of(&name).to_string();
    let real = sniff(&head).map(|s| s.to_string());
    let mut info = Info { name, path: path_str.to_string(), ext: ext.clone(), kind: kind.clone(), real_type: real.clone(),
        size_mb: ((meta.len() as f64 / 104857.6).round()) / 10.0, actions: vec![], entries: None, entry_count: None,
        preview: None, pages: None, note: None };
    let is_heic = ext == ".heic" || ext == ".heif" || real.as_deref() == Some("heic");
    if kind == "image" && !is_heic {
        info.actions = vec![act("to-jpg", "Convert to JPG"), act("to-png", "Convert to PNG"), act("to-pdf", "Convert to PDF")];
    } else if is_heic {
        info.note = Some("This is an iPhone HEIC photo. HEIC conversion needs the libheif library and is not in V1 yet — on Windows 11, open it in Photos and Save As JPG, or send it to yourself via WhatsApp which converts it.".into());
    } else if kind == "zip" || real.as_deref() == Some("zip") {
        let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        info.entry_count = Some(zip.len());
        let mut entries = Vec::new();
        for i in 0..zip.len().min(200) {
            if let Ok(e) = zip.by_index(i) { entries.push(Entry { name: e.name().to_string(), size_kb: ((e.size() as f64 / 102.4).round()) / 10.0 }); }
        }
        info.entries = Some(entries);
        info.actions = vec![act("extract", "Extract all files")];
    } else if kind == "docx" {
        info.actions = vec![act("docx-text", "Read as text"), act("docx-html", "Convert to web page (HTML)")];
    } else if kind == "text" {
        info.preview = Some(std::fs::read_to_string(path).unwrap_or_default().chars().take(8000).collect());
    } else if kind == "pdf" {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        info.pages = Some(count_pdf_pages(&data));
    } else if kind == "legacy-office" {
        info.note = Some("This is a very old Office format. BagdeTask V1 cannot convert it yet — try opening it in LibreOffice (free) and saving as the new format.".into());
    } else {
        info.note = Some(match &real {
            Some(r) => format!("The file name says \"{}\" but inside it is really a {} file. Rename it to .{} and it should open.", if ext.is_empty() { "no extension" } else { &ext }, r.to_uppercase(), r),
            None => "BagdeTask does not recognise this file type yet.".into(),
        });
    }
    Ok(info)
}
fn count_pdf_pages(data: &[u8]) -> usize {
    let s = String::from_utf8_lossy(data);
    let n = s.matches("/Type /Page").count() + s.matches("/Type/Page").count();
    let pages_nodes = s.matches("/Type /Pages").count() + s.matches("/Type/Pages").count();
    n.saturating_sub(pages_nodes).max(1)
}
pub fn out_path(path_str: &str, new_ext: &str) -> PathBuf {
    let path = Path::new(path_str);
    let dir = path.parent().unwrap_or(Path::new("."));
    let base = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut p = dir.join(format!("{}{}", base, new_ext));
    let mut n = 1;
    while p.exists() { n += 1; p = dir.join(format!("{} ({}){}", base, n, new_ext)); }
    p
}
#[derive(Serialize)]
pub struct ConvertResult { pub ok: bool, pub output: Option<String>, pub error: Option<String> }
fn ok(p: PathBuf) -> ConvertResult { ConvertResult { ok: true, output: Some(p.to_string_lossy().to_string()), error: None } }
fn err(e: String) -> ConvertResult { ConvertResult { ok: false, output: None, error: Some(e) } }

pub fn convert(path_str: &str, action: &str) -> ConvertResult {
    match action {
        "extract" => extract_zip(path_str).map(ok).unwrap_or_else(err),
        "docx-text" => docx_convert(path_str, false).map(ok).unwrap_or_else(err),
        "docx-html" => docx_convert(path_str, true).map(ok).unwrap_or_else(err),
        "to-jpg" | "to-png" | "to-pdf" => convert_image(path_str, action).map(ok).unwrap_or_else(err),
        _ => err("Unknown action.".into()),
    }
}
fn convert_image(path_str: &str, action: &str) -> Result<PathBuf, String> {
    let img = image::open(path_str).map_err(|e| format!("Could not read this image: {}", e))?;
    match action {
        "to-jpg" => { let out = out_path(path_str, ".jpg");
            img.to_rgb8().save_with_format(&out, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?; Ok(out) }
        "to-png" => { let out = out_path(path_str, ".png");
            img.save_with_format(&out, image::ImageFormat::Png).map_err(|e| e.to_string())?; Ok(out) }
        _ => { // to-pdf
            let out = out_path(path_str, ".pdf");
            let (w, h) = (img.width() as f32, img.height() as f32);
            let rgb = img.to_rgb8();
            let (doc, page, layer) = printpdf::PdfDocument::new("BagdeTask", printpdf::Mm(w * 25.4 / 96.0), printpdf::Mm(h * 25.4 / 96.0), "Layer 1");
            let image = printpdf::Image::from(printpdf::ImageXObject {
                width: printpdf::Px(img.width() as usize), height: printpdf::Px(img.height() as usize),
                color_space: printpdf::ColorSpace::Rgb, bits_per_component: printpdf::ColorBits::Bit8,
                interpolate: true, smask: None, image_data: rgb.into_raw(), image_filter: None, clipping_bbox: None,
            });
            image.add_to_layer(doc.get_page(page).get_layer(layer), printpdf::ImageTransform::default());
            let mut buf = std::io::BufWriter::new(std::fs::File::create(&out).map_err(|e| e.to_string())?);
            doc.save(&mut buf).map_err(|e| e.to_string())?;
            Ok(out)
        }
    }
}
fn extract_zip(path_str: &str) -> Result<PathBuf, String> {
    let f = std::fs::File::open(path_str).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let base = out_path(path_str, "");
    let folder = PathBuf::from(format!("{} (extracted)", base.to_string_lossy()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let root = folder.canonicalize().unwrap_or(folder.clone());
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let rel = entry.enclosed_name().ok_or("This ZIP contains unsafe paths and was not extracted.")?.to_path_buf();
        let target = folder.join(&rel);
        if !target.starts_with(&folder) && !target.starts_with(&root) { return Err("This ZIP contains unsafe paths and was not extracted.".into()); }
        if entry.is_dir() { std::fs::create_dir_all(&target).map_err(|e| e.to_string())?; }
        else {
            if let Some(parent) = target.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(folder)
}
fn docx_convert(path_str: &str, as_html: bool) -> Result<PathBuf, String> {
    let f = std::fs::File::open(path_str).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut xml = String::new();
    zip.by_name("word/document.xml").map_err(|_| "Not a valid DOCX file.".to_string())?
        .read_to_string(&mut xml).map_err(|e| e.to_string())?;
    // paragraphs: split on </w:p>, collect <w:t> text
    let mut paras: Vec<String> = Vec::new();
    for para in xml.split("</w:p>") {
        let mut text = String::new();
        for part in para.split("<w:t").skip(1) {
            if let Some(gt) = part.find('>') {
                if let Some(end) = part[gt..].find("</w:t>") {
                    text.push_str(&xml_unescape(&part[gt + 1..gt + end]));
                }
            }
        }
        if !text.trim().is_empty() { paras.push(text); }
    }
    let out = out_path(path_str, if as_html { ".html" } else { ".txt" });
    let content = if as_html {
        format!("<!doctype html><meta charset=\"utf-8\"><title>{}</title><body style=\"font-family:Segoe UI,Arial;max-width:760px;margin:40px auto;line-height:1.6\">{}</body>",
            Path::new(path_str).file_name().unwrap_or_default().to_string_lossy(),
            paras.iter().map(|p| format!("<p>{}</p>", html_escape(p))).collect::<Vec<_>>().join("\n"))
    } else { paras.join("\n\n") };
    std::fs::write(&out, content).map_err(|e| e.to_string())?;
    Ok(out)
}
fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}
fn html_escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

#[cfg(test)]
mod tests {
    #[test] fn kinds_and_sniff() {
        assert_eq!(super::kind_of("a.HEIC"), "image");
        assert_eq!(super::kind_of("a.docx"), "docx");
        assert_eq!(super::sniff(b"%PDF-1.7"), Some("pdf"));
        assert_eq!(super::sniff(&[0x50, 0x4b, 3, 4]), Some("zip"));
    }
    #[test] fn inspect_text_and_zip() {
        let dir = std::env::temp_dir().join("bagdetask-test");
        std::fs::create_dir_all(&dir).unwrap();
        let txt = dir.join("note.txt"); std::fs::write(&txt, "hello bagdetask").unwrap();
        let info = super::inspect(txt.to_str().unwrap()).unwrap();
        assert_eq!(info.kind, "text"); assert!(info.preview.unwrap().contains("hello"));
        let zp = dir.join("t.zip");
        { let f = std::fs::File::create(&zp).unwrap();
          let mut z = zip::ZipWriter::new(f);
          z.start_file("a.txt", zip::write::SimpleFileOptions::default()).unwrap();
          use std::io::Write; z.write_all(b"x").unwrap(); z.finish().unwrap(); }
        let zi = super::inspect(zp.to_str().unwrap()).unwrap();
        assert_eq!(zi.entry_count, Some(1));
        let r = super::convert(zp.to_str().unwrap(), "extract");
        assert!(r.ok); assert!(std::path::Path::new(&r.output.unwrap()).join("a.txt").exists());
    }
    #[test] fn image_convert() {
        let dir = std::env::temp_dir().join("bagdetask-test");
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("px.png");
        image::RgbImage::from_pixel(4, 4, image::Rgb([11, 42, 91])).save(&png).unwrap();
        let r = super::convert(png.to_str().unwrap(), "to-jpg"); assert!(r.ok, "{:?}", r.error);
        let r2 = super::convert(png.to_str().unwrap(), "to-pdf"); assert!(r2.ok, "{:?}", r2.error);
        let head = std::fs::read(r2.output.unwrap()).unwrap();
        assert_eq!(&head[0..4], b"%PDF");
    }
}

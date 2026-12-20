//! Local, cancellable OCR of a screenshot or the active draft's PNG.
use super::*;
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

mod image;
mod tesseract;
use image::Gray;

pub(in crate::desktop) const READY: u32 = WM_APP + 30;

struct Recognition {
    generation: u64,
    image: bool,
    deadline: Instant,
    result: Result<String, String>,
}

static RESULT: Mutex<Option<Recognition>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub(super) fn region(app: &App, rgb: Vec<u8>, w: i32, h: i32) {
    start(app, "auto".into(), move || {
        Ok(Gray::rgb(rgb, w as usize, h as usize))
    });
}

pub(in crate::desktop) fn attachment(app: &App, v: &Value) {
    let language = v["language"]
        .as_str()
        .filter(|s| matches!(*s, "zh-CN" | "zh-TW" | "en-US"))
        .unwrap_or("auto");
    let Some(encoded) = app.image.clone() else {
        app.notice("请先添加图片。");
        return;
    };
    start(app, language.into(), move || Gray::from_png(&encoded))
}

fn start(
    app: &App,
    language: String,
    source: impl FnOnce() -> Result<Gray, String> + Send + 'static,
) {
    if RUNNING.swap(true, Ordering::AcqRel) {
        app.notice("正在识别上一张图片。");
        return;
    }
    let generation = app.drafts.generation;
    let image = app.image.is_some();
    let owner = app.h as usize;
    CANCEL.store(false, Ordering::Release);
    let worker = std::thread::Builder::new().spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        let result = source().and_then(|g| recognize(&g, &language, deadline));
        *RESULT.lock().unwrap() = Some(Recognition {
            generation,
            image,
            deadline,
            result,
        });
        // SAFETY: no pointers in the message; destroyed windows reject the post.
        unsafe {
            PostMessageW(owner as HWND, READY, 0, 0);
        }
    });
    match worker {
        Ok(_) => app.post(json!({"type":"ocr","state":"working"})),
        Err(e) => {
            RUNNING.store(false, Ordering::Release);
            app.post(json!({"type":"ocr","state":"error","text":e.to_string()}));
        }
    }
}
fn stopped(deadline: Instant) -> bool {
    CANCEL.load(Ordering::Acquire) || Instant::now() >= deadline
}
pub(in crate::desktop) fn cancel(app: &App) {
    if RUNNING.load(Ordering::Acquire) {
        CANCEL.store(true, Ordering::Release);
        app.post(json!({"type":"ocr","state":"cancelled"}));
    }
}

// Recommendations use Windows OCR only. Never start an external program or
// send a screenshot to a model without a user action. Keep only the latest job.
pub(in crate::desktop) fn hint(app: &App, revision: u32, data: String) {
    static PENDING: Mutex<Option<(u32, String)>> = Mutex::new(None);
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    let mut pending = PENDING.lock().unwrap();
    *pending = Some((revision, data));
    if ACTIVE.swap(true, Ordering::AcqRel) {
        return;
    }
    let sender = app.replies.clone();
    let window = app.h as usize;
    std::thread::spawn(move || {
        while let Some((id, encoded)) = {
            let mut slot = PENDING.lock().unwrap();
            if slot.is_none() {
                ACTIVE.store(false, Ordering::Release);
            }
            slot.take()
        } {
            let Ok(gray) = Gray::from_png(&encoded) else {
                continue;
            };
            let deadline = Instant::now() + Duration::from_secs(3);
            if let Ok(text) = native_text(&gray, "auto", deadline, false)
                && !text.trim().is_empty()
            {
                let sample = text.chars().take(1600).collect();
                if sender.send(Reply::ImageHint(id, sample)).is_err() {
                    break;
                }
                // SAFETY: wake the owner thread without passing a pointer.
                unsafe {
                    PostMessageW(window as HWND, RESPONSE, 0, 0);
                }
            }
        }
    });
}

pub(in crate::desktop) fn quick_text(encoded: &str) -> Result<String, String> {
    let image = Gray::from_png(encoded)?;
    let text = native_text(
        &image,
        "auto",
        Instant::now() + Duration::from_secs(15),
        false,
    )
    .map_err(|_| "当前模型不支持图片，Windows 也无法识别文字。请检查 OCR 语言包或切换视觉模型。")?;
    if text.trim().is_empty() {
        return Err("未识别到文字。请换用更清晰的截图或支持图片的模型。".into());
    }
    Ok(text)
}

fn native_text(
    g: &Gray,
    language: &str,
    deadline: Instant,
    interactive: bool,
) -> windows::core::Result<String> {
    // SAFETY: all WinRT interfaces are released before leaving this worker apartment.
    unsafe {
        match RoInitialize(RO_INIT_MULTITHREADED) {
            Ok(()) => {
                let result = windows_ocr(g, language, deadline, interactive);
                RoUninitialize();
                result
            }
            Err(e) => Err(e),
        }
    }
}
fn recognize(g: &Gray, language: &str, deadline: Instant) -> Result<String, String> {
    let native = native_text(g, language, deadline, true);
    if stopped(deadline) || native.as_ref().is_ok_and(|s| !s.trim().is_empty()) {
        return Ok(native.unwrap_or_default());
    }
    if let Some(result) = tesseract::read(g, language, deadline) {
        return result.map_err(|e| format!("本地 OCR 失败，请检查 Tesseract 语言包。{e}"));
    }
    native.map_err(|e| format!("Windows OCR 不可用，请检查识别语言包或安装本机 Tesseract。{e}"))
}

fn matches_language(language: &str, tag: &str) -> bool {
    // Installed recognizers may emit a script subtag with or without a region.
    let tag = tag.to_ascii_lowercase();
    language == "auto"
        || tag.eq_ignore_ascii_case(language)
        || match language {
            "zh-CN" => tag.starts_with("zh-hans") || tag == "zh-sg",
            "zh-TW" => tag.starts_with("zh-hant") || matches!(tag.as_str(), "zh-hk" | "zh-mo"),
            "en-US" => tag == "en" || tag.starts_with("en-"),
            _ => false,
        }
}

fn windows_ocr(
    g: &Gray,
    language: &str,
    deadline: Instant,
    interactive: bool,
) -> windows::core::Result<String> {
    let expired = || {
        if interactive {
            stopped(deadline)
        } else {
            Instant::now() >= deadline || RUNNING.load(Ordering::Acquire)
        }
    };
    let max = OcrEngine::MaxImageDimension()? as usize;
    let gray = g.prepare(max);
    let writer = DataWriter::new()?;
    writer.WriteBytes(&gray.data)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Gray8,
        gray.width as i32,
        gray.height as i32,
    )?;
    let available = OcrEngine::AvailableRecognizerLanguages()?;
    let mut languages = Vec::new();
    for i in 0..available.Size()? {
        let lang = available.GetAt(i)?;
        let tag = lang.LanguageTag()?.to_string();
        if matches_language(language, &tag) {
            languages.push((tag, lang));
        }
    }
    // A Chinese recognizer covers mixed Chinese/English screenshots. If it
    // returns no text, try a different installed language before reporting empty.
    languages.sort_by_key(|(tag, _)| {
        if tag.eq_ignore_ascii_case(language) || tag.starts_with("zh") {
            0
        } else if tag.starts_with("en") {
            1
        } else {
            2
        }
    });
    let mut attempted = false;
    for (_, language) in languages {
        if expired() {
            break;
        }
        let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) else {
            continue;
        };
        let operation = engine.RecognizeAsync(&bitmap)?;
        while operation.Status()?.0 == 0 {
            if expired() {
                let _ = operation.Cancel();
                return Ok(String::new());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let lines = operation.GetResults()?.Lines()?;
        attempted = true;
        let mut text = String::new();
        for i in 0..lines.Size()? {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&lines.GetAt(i)?.Text()?.to_string());
        }
        if !text.trim().is_empty() {
            return Ok(text);
        }
    }
    if !attempted {
        return Err(windows::core::Error::new(
            windows::core::HRESULT(0x80070490u32 as i32),
            "未找到对应的 OCR 语言包",
        ));
    }
    Ok(String::new())
}

pub(in crate::desktop) fn finish(app: &mut App) {
    let Some(job) = RESULT.lock().unwrap().take() else {
        return;
    };
    RUNNING.store(false, Ordering::Release);
    if CANCEL.load(Ordering::Acquire) {
        return;
    }
    let (state, text) = if app.drafts.generation != job.generation
        || app.image.is_some() != job.image
        || app.materials_locked()
    {
        ("cancelled", "草稿已经变化，未应用之前的识别结果。".into())
    } else if stopped(job.deadline) {
        ("timeout", "识别超时，请缩小选区后重试。".into())
    } else {
        match job.result {
            Ok(s) if s.trim().is_empty() => (
                "empty",
                "没有识别到文字，请放大文字、检查语言包或重新框选。".into(),
            ),
            Ok(s) => {
                app.post(json!({"type":"ocr","state":"done"}));
                app.forward(json!({"type":"selection","text":s,"label":"截图识字"}));
                return;
            }
            Err(e) => ("error", e),
        }
    };
    app.post(json!({"type":"ocr","state":state,"text":text}));
}

use super::*;
mod ocr;
pub(super) use ocr::{READY, attachment, cancel, finish, quick_text};

mod clipboard;

pub fn shortcut(app: &mut App) {
    snip(app, None)
}

/// Prepare the user's chosen region and instruction for review, without
/// replacing the clipboard or sending a request to the model.
pub fn selection(app: &mut App, instruction: &str) {
    snip(app, Some(instruction))
}

fn snip(app: &mut App, instruction: Option<&str>) {
    let can_attach = !app.materials_locked() && app.image.is_none();
    if instruction.is_some() && (app.cancel.is_some() || app.approval.is_some()) {
        app.open();
        app.notice(tr(
            "Finish the current task and remove any attached image first.",
            "请先完成当前任务并移除已添加的图片。",
        ));
        return;
    }
    // SAFETY: only the host UI thread changes its window's visibility.
    let visible = unsafe { IsWindowVisible(app.h) != 0 && IsIconic(app.h) == 0 };
    if visible {
        app.hide();
    }
    let result = capture::select();
    let (pixels, width, height) = match result {
        Ok(Some(area)) => area,
        Ok(None) => {
            if visible {
                app.open();
            }
            return;
        }
        Err(e) => {
            app.open();
            app.forward(serde_json::json!({"type":"notice","text":e.to_string()}));
            return;
        }
    };
    if instruction.is_none() {
        match clipboard::copy(app.h, &pixels, width, height) {
            Ok(version) => import::captured(version),
            Err(e) => {
                app.open();
                let text = format!("{} · {e}", tr("Cannot copy screenshot", "截图复制失败"));
                app.forward(serde_json::json!({"type":"notice", "text":text}));
                if !can_attach {
                    return;
                }
            }
        }
    }
    match capture::encode(&pixels, width, height) {
        Ok(image) if instruction.is_none() && !can_attach => {
            // Keep the old draft and task intact, even when an earlier snip is
            // already attached. Explicit captures are independent of auto-paste.
            app.reveal();
            if app.web.is_some() {
                app.drafts.quick_image = Some(image);
            }
        }
        Ok(image) => {
            app.open();
            if let Some(text) = instruction {
                app.forward(serde_json::json!({"type":"regionReady","text":text,"image":image}));
            } else {
                app.drafts.automatic_image = false;
                app.image = Some(image);
                app.web_files();
            }
        }
        Err(e) => {
            app.open();
            app.forward(serde_json::json!({"type":"notice","text":e.to_string()}));
        }
    }
}

pub fn choose(app: &mut App, mode: i32) {
    if !(1..=4).contains(&mode) {
        return;
    }
    if mode == 2 && app.image.is_some() {
        ocr::attachment(app, &serde_json::Value::Null);
        return;
    }
    app.hide();
    let result = collect(mode, app);
    app.open();
    match result {
        Ok(Some(image)) => {
            ocr::cancel(app);
            app.drafts.automatic_image = false;
            app.image = Some(image);
        }
        Ok(None) => {}
        Err(e) => alert(app.h, &e.to_string()),
    }
}
fn collect(mode: i32, app: &mut App) -> io::Result<Option<String>> {
    let Some((mut pixels, width, mut height)) = capture::select()? else {
        return Ok(None);
    };
    if mode == 2 {
        app.drafts.automatic_image = false;
        app.image = capture::encode(&pixels, width, height).ok();
        ocr::region(app, pixels, width, height);
        return Ok(None);
    }
    if mode == 3 {
        pin::show(pixels, width, height)?;
        return Ok(None);
    }
    if mode == 4 {
        loop {
            app.open();
            let more = confirm(
                null_mut(),
                tr(
                    "Scroll the source, then choose Yes to add another region. No finishes.",
                    "滚动原窗口后继续截图，取消则完成拼接。",
                ),
            );
            app.hide();
            if !more {
                break;
            }
            let Some((next, w, h)) = capture::select()? else {
                break;
            };
            if w > width {
                app.notice("选区宽于第一段，已保留之前的截图。");
                break;
            }
            let common = w;
            if i64::from(width) * i64::from(height + h) > 4_000_000 {
                app.notice("已到 400 万像素上限，已保留之前的截图。");
                break;
            }
            for row in next.chunks_exact(w as usize * 3) {
                pixels.extend_from_slice(&row[..common as usize * 3]);
                pixels.resize(pixels.len() + (width - common) as usize * 3, 255);
            }
            height += h;
        }
    }
    capture::encode(&pixels, width, height).map(Some)
}

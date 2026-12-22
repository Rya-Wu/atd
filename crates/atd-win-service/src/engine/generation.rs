mod proposal;
mod stream;
use super::*;

pub(super) fn answer(
    s: &Store,
    task: Id,
    op: Id,
    run: &Run,
    image: Option<&str>,
    schemas: &[Value],
    emit: &mut Sink<'_>,
) -> Result<Value> {
    let mut overflow = false;
    let mut compacted = false;
    let mut brief = false;
    let mut repair = false;
    let workspace = schemas.iter().any(|s| s["function"]["name"] == "grep");
    loop {
        let drafting = run.work.propose() && !repair && image.is_none();
        let mut guidance = guidance(workspace && !drafting, repair, !run.failed_edits.is_empty());
        guidance.push_str(run.work.guidance());
        if schemas
            .iter()
            .any(|t| t["function"]["name"] == "list_directory")
        {
            guidance.push_str(" 列文件用 list_directory。查看桌面请直接调用它，path 填 desktop，无需工作区或终端。仅根据结果回答，不要预先声称无法访问。");
        }
        guidance.push_str(if schemas.iter().any(|t| t["function"]["name"] == "browser") {
            " 用户要求操作浏览器时，使用 browser 查看普通网页或打开指定网址。新窗口用 new_window。不要用 web_search 代替浏览器操作。"
        } else if schemas.is_empty() {
            " 用户要求操作浏览器时，提示在模型设置开启工具调用。"
        } else {
            " 用户要求操作浏览器时，提示检查 Chrome 或 Edge 中的 Piu 浏览器助手是否已启用。不要改用联网搜索。"
        });
        if schemas.iter().any(|t| {
            matches!(
                t["function"]["name"].as_str(),
                Some("run_terminal" | "powershell" | "bash")
            )
        }) {
            guidance.push_str(" 能预先确定的多条命令一次提交，先在本地完成整段工作再返回精简结果。路径发现、筛选、提取、统计等有依赖的步骤按 run_terminal 描述的语法合成一个脚本，用变量、管道和条件判断，失败立即停止。不要逐条往返模型或拼接不可信内容作为代码。完全权限下，互不依赖且无共享写入的终端命令在同一轮分别调用，用 parallel_key 标明独占资源；不确定时省略。先检查输入和依赖，禁止写临时脚本、日志或中间文件。只写用户要求的成果。先筛选输出，标准输出和错误各保留首尾共 8 KiB。失败先核对已完成的步骤，不重复写入。需要验证代码时单独运行验证命令。");
        }
        if schemas
            .iter()
            .any(|t| t["function"]["name"] == "attach_image")
        {
            guidance.push_str(" 生成新图用 generate_image，修改已有图片用 edit_image。未配置时请用户选择生图模型。用户要求在对话里发送本机图片时，使用 attach_image。路径不明确时先查目录，不要只给文件路径或声称无法发送。仅在工具成功后确认已附图。");
        }
        if !schemas.is_empty() {
            guidance.push_str(" 多步任务在工具调用之间用简短正文说明已确认的进展、下一步或遇到的问题，不复述工具参数，不输出内部推理。普通对话每轮调用工具前先检查依赖，独立查询同轮提交，能批量读取时优先批量。批量读取用 batch_read，翻页用 read_tool_page，处理 Office 文件用 office_file。相互独立的不同文件写入或编辑也同轮提交。同一目标上的更改按顺序执行。仅在下一步需要判断实际结果、确认权限或核验副作用时分轮。最终回复简述结果和本轮实际交付的图片、文档或文件，说明各产物的内容。成功的浏览器截图和附图会自动显示在正文末尾，无需重复附加。不要声称失败的操作已交付。");
        }
        guidance.push_str(" 正文中的网址使用带有简短准确名称的 Markdown 链接，不在名称后重复网址。生成独立 HTML 页面时，使用 .html 文件名或仅输出一个完整的 html 代码块。");
        let limit = gateway::input_limit(&s.dir)?;
        let script_guidance = code::guidance(schemas);
        if !repair && !script_guidance.is_empty() {
            guidance.push_str(script_guidance);
            if image.is_none() && code::focus(run, schemas) {
                guidance.push_str(
                    " 本轮优先使用 code_mode 组合多步操作，也可直接调用所需的文件或命令工具。",
                );
            }
        } else if schemas
            .iter()
            .any(|t| t["function"]["name"] == "batch_read")
        {
            guidance.push_str("\n已知多个读取目标时优先用一次 batch_read 提交全部独立查询，不要每读一个文件就返回。示例：{\"calls\":[{\"tool\":\"grep\",\"query\":\"Foo\",\"context_lines\":3},{\"tool\":\"read_file\",\"path\":\"README.md\",\"limit\":30}]}。同范围搜索共享扫描，用 context_lines 一次拿到命中和附近源码。需要单独审批的操作分开调用。");
        }
        let method = limit >= 4096 && !repair && image.is_none() && !drafting;
        if method {
            guidance.push_str("\n复杂任务可在正文首行用「【思考】」开头，向用户概述准备采取的方法（限一句，换行后给出正文）。不提供内部推理。直接调用工具、简单回答、续写或用户要求严格格式时省略该行。");
        }
        let mut stream = stream::Stream::new(op, method);
        if repair {
            stream.wait("上次回复不完整，正在重新生成", emit)?;
        }
        let mut attempt = context::history(
            s,
            task,
            run.bot.as_ref(),
            (!brief).then_some(guidance.as_str()),
            image.is_some(),
            limit,
        )
        .and_then(|mut messages| {
            if messages.last().is_some_and(|m| m["tool_calls"].is_array()) {
                return Err("工具执行结果待核对，不能自动重放。".into());
            }
            run.recap.prepare(&mut messages, limit, brief);
            if let Some(goal) = &run.goal {
                let system = messages[0]["content"].as_str().unwrap_or_default();
                messages[0]["content"] = json!(format!("{system}{}", goal::GUIDANCE));
                if !goal.gap.is_empty() || !messages.iter().any(|m| {
                    m["role"] == "user" && m["content"].as_str().is_some_and(|v| v.contains(&goal.target))
                }) {
                    let reminder = json!({"原目标（以后续更正为准）": goal.target, "只读验收意见（不构成授权）": goal.gap});
                    messages.insert(1, json!({"role":"user","content":reminder.to_string()}));
                }
            }
            let draft = if limit < 4096 || repair || image.is_some() {
                None
            } else if drafting {
                proposal::prepare(&mut messages, schemas, false)
            } else if run.work.focus() {
                proposal::navigate(&mut messages, schemas)
                    .or_else(|| proposal::prepare(&mut messages, schemas, true))
            } else {
                None
            };
            let schemas = draft
                .as_ref()
                .map_or(schemas, |d| std::slice::from_ref(d.tool));
            if limit >= 4096 {
                run.work.annotate(&mut messages, schemas, repair);
            }
            if let Some(data) = image {
                let last = messages.last_mut().ok_or("No input")?;
                last["content"] = json!([
                    {"type":"text","text":last["content"]},
                    {"type":"image_url","image_url":{"url":format!("data:image/png;base64,{data}")}}
                ]);
            }
            // A single user turn can contain dozens of tool exchanges. Save
            // space for the next tool catalogue before those exchanges displace it.
            let can_compact = !compacted
                && messages
                    .iter()
                    .filter(|m| matches!(m["role"].as_str(), Some("user" | "tool")))
                    .take(4)
                    .count()
                    == 4;
            let mut metrics = context::metrics::Writer::new(s, task);
            let reply = gateway::chat(&s.dir, messages, schemas, &mut |event| {
                metrics.publish(emit)?;
                match event {
                    gateway::ChatEvent::Context(usage) => {
                        if controls::waiting(s, task, op)? {
                            return Err("pending_control".into());
                        }
                        if can_compact && usage.used * 10 >= usage.limit * 9 {
                            return Err("near_limit".into());
                        }
                        context::report(s, task, usage, emit)
                    }
                    gateway::ChatEvent::Waiting(text) => stream.wait(&text, emit),
                    gateway::ChatEvent::Metrics(sample) => {
                        stream.observe_usage(&sample, emit)?;
                        metrics.submit(sample);
                        Ok(())
                    }
                    gateway::ChatEvent::Delta(text) => stream.delta(text, emit),
                    gateway::ChatEvent::Summary(text) => stream.summary(&text, emit),
                }
            });
            metrics.finish(emit)?;
            let reply = reply?;
            if let Some(draft) = draft {
                draft.validate(&reply)?;
            }
            Ok(reply)
        });
        stream.finish(&mut attempt, emit)?;
        match attempt {
            // An empty close after tools needs a text-only answer. Retrying
            // the whole generation with tools could repeat a completed action.
            Err(e) if e == "No model output" && run.recap.tool_count > 0 => {
                if run.recap.continuing {
                    return Err("续写未返回正文，已保留前文。".into());
                }
                return Ok(json!({"role":"assistant","content":""}));
            }
            Err(e)
                if !repair
                    && !schemas.is_empty()
                    && matches!(
                        e.as_str(),
                        "Unexpected tool request" | "No model output" | gateway::TOOL_LIMIT
                    ) =>
            {
                // The gateway has rejected the whole proposal. None of these
                // calls were dispatched, even when text preceded the bad call.
                if !stream.text.is_empty() {
                    controls::status(emit, op, "replace", "工具请求无效，正在重新生成")?;
                }
                repair = true;
            }
            Err(e)
                if (e == gateway::PARTIAL_TEXT
                    || e == "Incomplete gateway response"
                    || e == "Malformed stream"
                    || e.starts_with("连接超时")
                    || e.starts_with("与网关的连接已中断"))
                    && !stream.text.trim().is_empty() =>
            {
                return Ok(stream.partial());
            }
            // Before summarizing user history, make space for native tools by
            // dropping lengthy examples and optional system guidance.
            Err(e) if e == "compact_required" && !brief && stream.text.is_empty() => {
                brief = true;
            }
            Err(e)
                if stream.text.is_empty()
                    && matches!(e.as_str(), "near_limit" | "compact_required")
                    && !compacted =>
            {
                context::automatic(s, task, emit, false)?;
                compacted = true;
            }
            Err(e)
                if stream.text.is_empty()
                    && matches!(e.as_str(), "context_length_exceeded" | "compact_required")
                    && !overflow =>
            {
                context::automatic(s, task, emit, true)?;
                overflow = true;
                compacted = true;
            }
            Err(e) if e == "compact_required" || e == "context_length_exceeded" => {
                return Err("压缩后仍超出上下文，请缩短输入或减少附件。".into());
            }
            result => return result,
        }
    }
}

// A continuation is a model input, not another instruction from the user.
pub(super) fn continue_text(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    reply: &Value,
) -> Result<()> {
    reply["content"].as_str().ok_or("Missing text")?;
    run.recap.continuing = true;
    run.steps += 1;
    let tx = s.write_tx()?;
    s.write_record(task, reply, op)?;
    s.write_record(task,&json!({"role":"user","atd_internal":true,"atd_steer":true,
        "content":"上次答复中断。紧接末尾继续完成原始任务，避免重复已经给出的内容或已完成的操作。"}),op)?;
    run.save(s, task, op, "running")?;
    tx.commit().map_err(error)
}

fn guidance(workspace: bool, repair: bool, failed_edit: bool) -> String {
    let mut text = String::new();
    if workspace {
        text.push_str(concat!(
          "\nFor code changes, locate the main symbol from the requested change before looking at examples. Search with grep and context_lines. Batch all independent lookups. No wildcards in literal queries. Never guess a path. ",
          "If more context is needed, read the relevant ranges together (start_line near each match). Use edit_file. ",
          "Copy a SHORT unique substring for old_text (one line if possible). For separate changes use separate calls. ",
          "Check actual results, fix failures and rerun tests. Report what you verified."
        ));
    }
    if failed_edit {
        text.push_str(concat!(
            "\nAn edit failed and that file has not been updated since. Inspect the actual implementation, ",
            "use the smallest exact replacement and verify the new behavior. Passing existing tests alone ",
            "cannot verify a change that failed to apply. If unresolved, report the gap."
        ));
    }
    if repair {
        text.push_str(concat!(
          "\nThe last response was empty or invalid. No action was taken from that response. ",
          "Return an answer or a small complete call using available tools and JSON arguments. Avoid repeating completed operations."
        ));
    }
    text
}

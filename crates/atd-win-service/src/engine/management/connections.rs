use super::*;

pub(super) fn profiles(s: &Store) -> Result<Value> {
    let mut config = parse(gateway::settings(&s.dir)?)?;
    config
        .as_object_mut()
        .ok_or("缺少配置")?
        .remove("connections");
    for p in config["profiles"]
        .as_object_mut()
        .ok_or("缺少模型")?
        .values_mut()
    {
        p.as_object_mut().ok_or("配置无效")?.retain(|key, _| {
            matches!(
                key.as_str(),
                "model"
                    | "gateway"
                    | "can_generate"
                    | "base_url"
                    | "vision_model"
                    | "image_model"
                    | "tool_model"
                    | "agent_model"
                    | "max_tokens"
                    | "context_limit"
            )
        });
    }
    Ok(config)
}
pub(super) fn model(s: &Store, r: &Request) -> Result<String> {
    let mut config = parse(gateway::settings(&s.dir)?)?;
    let name = r.name.as_str();
    let active = config["selected"] == name;
    let profiles = config["profiles"].as_object_mut().ok_or("配置无效")?;
    if !profiles.contains_key(name) && r.action != "save" {
        return Err("未找到模型连接".into());
    }
    if r.action == "remove" {
        if active {
            return Err("请先切换到其他模型连接".into());
        }
        profiles.remove(name);
        gateway::configure(&s.dir, &config.to_string(), None, None)?;
        return Ok("已移除模型连接".into());
    }
    if !profiles.contains_key(name) {
        r.value("base_url")?;
        r.value("model")?;
    }
    let previous_url = profiles
        .get(name)
        .and_then(|p| p["base_url"].as_str())
        .map(str::to_owned);
    let profile = profiles.entry(name).or_insert(json!({}));
    profile
        .as_object_mut()
        .ok_or("配置无效")?
        .extend(r.data.clone());
    let url = profile["base_url"].as_str().ok_or("请选择模型地址")?;
    let local = url.starts_with("http://localhost:")
        || url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://[::1]:");
    if previous_url.as_deref() != Some(url) {
        profile["allow_public"] = json!(!local);
    }
    if !active || r.data.contains_key("base_url") {
        config["local_only"] = json!(local)
    }
    config["selected"] = json!(name);
    let draft = config.to_string();
    let detected = gateway::probe(&s.dir, Some(&draft), None)
        .map_err(|_| "检测未通过，请在模型设置检查地址、模型与密钥。")?;
    let features = &detected.features;
    if r.action == "probe" {
        return Ok(json!({"chat":true,"tools":features.tools,"vision":features.vision,"stream":features.stream}).to_string());
    }
    gateway::configure(&s.dir, &draft, None, Some(detected))?;
    Ok(format!("已检测并切换到 {name}"))
}

pub(super) fn rules(s: &Store) -> Result<Value> {
    let exists: bool =
        s.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='wake_rules')",
            [],
            |r| r.get(0),
        )
        .map_err(error)?;
    if !exists {
        return Ok(json!([]));
    }
    Ok(Value::Array(automation::panel::rows(s)?))
}

pub(super) fn automate(s: &Store, task: Id, op: Id, r: &Request) -> Result<String> {
    let panel = |payload: Value| -> Result<Value> {
        let mut reply = None;
        automation::dispatch(
            s,
            task,
            op,
            &format!("automation panel {payload}"),
            &mut |e| {
                if let Event::Info { text } = e {
                    reply = Some(text)
                }
                Ok(())
            },
        )?;
        parse(reply.ok_or("未收到任务状态")?)
    };
    if r.action == "save" {
        if !matches!(
            r.value("kind")?,
            "daily" | "weekday" | "every" | "idle" | "watch" | "after"
        ) {
            return Err("该任务类型需在设置中创建".into());
        }
        let mut draft = Value::Object(r.data.clone());
        if draft.get("param").is_none() {
            draft["param"] = json!("")
        }
        let data = panel(json!({"op":"preview","draft":draft}))?;
        let preview = &data["preview"];
        if !r.name.is_empty() && preview["replaces"] != r.name {
            return Err("定时任务编号或类型已改变，请重新查询".into());
        }
        panel(
            json!({"op":"confirm","id":preview["id"],"draft":draft,"replaces":preview["replaces"]}),
        )?;
        return Ok(json!({"id":preview["id"],"kind":preview["kind"],"enabled":true}).to_string());
    }
    panel(json!({"op":r.action,"id":r.name}))?;
    Ok("自动化任务已更新".into())
}

pub(in crate::engine) fn prepare_direct(s: &Store, args: &Value) -> Result<String> {
    let revision = gateway::fingerprint(&s.dir)?;
    if args["area"] == "model" && args["action"] != "list" {
        concurrency::exclusive(s)?;
        if gateway::fingerprint(&s.dir)? != revision {
            return Err("连接已改变，请重新发起。".into());
        }
    }
    Ok(revision)
}

pub(in crate::engine) fn changed(s: &Store, run: &Run, revision: Option<String>) -> bool {
    gateway::fingerprint(&s.dir).ok() != revision
        || run.bot.as_ref().is_some_and(|b| b.current(s).is_err())
}

pub(in crate::engine) fn finish_change(
    s: &Store,
    task: Id,
    op: Id,
    emit: &mut Sink<'_>,
) -> Result<&'static str> {
    let text = "当前连接或 Bot 配置已变更。本轮已结束，请查看上方操作结果。".to_string();
    let tx = s.write_tx()?;
    s.write_record(task, &json!({"role":"assistant","content":text}), op)?;
    tx.execute("DELETE FROM runs WHERE task=?", [task.get()])
        .map_err(error)?;
    tx.commit().map_err(error)?;
    emit(Event::Delta { text })?;
    controls::status(emit, op, "done", "")?;
    Ok("completed")
}

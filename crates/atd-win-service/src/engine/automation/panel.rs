use super::*;

// IDs are strings on the WebView boundary. Native operation IDs may exceed the
// range of integers that JavaScript can represent exactly.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum PanelAction {
    List,
    Preview {
        draft: Draft,
    },
    Confirm {
        id: String,
        draft: Draft,
        replaces: Option<String>,
        secret: Option<String>,
    },
    Pause {
        id: String,
    },
    Remove {
        id: String,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    kind: String,
    param: String,
    bot: Option<String>,
    prompt: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    time: String,
    #[serde(default)]
    mentions_only: bool,
    #[serde(default)]
    weekdays: bool,
}

impl Draft {
    fn resolve(&self, s: &Store, id: Id) -> Result<Rule> {
        let prompt = self.prompt.trim();
        if prompt.is_empty() || prompt.contains('\0') {
            return Err("请填写任务内容".into());
        }
        let text = match &self.bot {
            Some(name) if !name.is_empty() && !name.contains(char::is_whitespace) => {
                format!("@{name} {prompt}")
            }
            Some(_) => return Err("请选择有效的 Bot".into()),
            None if prompt.starts_with('@') => {
                return Err("请在「执行 Bot」中选择角色，并移除任务开头的 @名称".into());
            }
            None => prompt.to_owned(),
        };
        if text.len() > 4096 {
            return Err("请将角色名称与任务内容缩短至 4096 字节以内".into());
        }
        let param = self.param.trim();
        if matches!(self.kind.as_str(), "git" | "feishu") {
            let mut r = rule(s, id, &format!("after {text}"))?;
            if r.bot.is_none() {
                return Err("请选择已启用后台权限的执行 Bot".into());
            }
            r.kind = self.kind.clone();
            r.source = self.source.trim().into();
            if self.kind == "git" {
                r.weekdays = self.weekdays;
                if !local(param) {
                    return Err("请选择本机固定磁盘的 Git 仓库根目录".into());
                }
                tools::branch_log(&s.dir, Path::new(param), &r.source)?;
                r.seconds =
                    atd_win_contracts::clock_minutes(&self.time).ok_or("请选择汇总时间")? * 60;
            } else {
                r.mentions_only = self.mentions_only;
                let valid = |id: &str, prefix: &str| {
                    id.len() > prefix.len()
                        && id.len() <= 128
                        && id.starts_with(prefix)
                        && id
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                };
                if !valid(param, "oc_") || !valid(&r.source, "cli_") {
                    return Err("请检查飞书群 ID 和应用 ID".into());
                }
                r.seconds = 120;
            }
            r.path = param.into();
            return Ok(r);
        }
        let args = match self.kind.as_str() {
            "after" if param.is_empty() => text,
            "watch" if !param.is_empty() && !param.contains('|') => format!("{param} | {text}"),
            "daily" | "weekday" if atd_win_contracts::clock_minutes(param).is_some() => {
                format!("{param} {text}")
            }
            "every" | "idle" if param.parse::<u32>().is_ok_and(|n| (1..=10080).contains(&n)) => {
                format!("{param} {text}")
            }
            _ => return Err("请检查触发方式、时间、间隔或目录".into()),
        };
        rule(s, id, &format!("{} {args}", self.kind))
    }
}

fn details(rule: &Rule) -> Result<Value> {
    let config: Value = serde_json::from_str(&rule.config).map_err(error)?;
    let profile = &config["profiles"][config["selected"].as_str().ok_or("缺少连接")?];
    let param = match rule.kind.as_str() {
        "daily" | "weekday" => timing(rule),
        "watch" | "git" | "feishu" => rule.path.clone(),
        "after" => String::new(),
        _ => (rule.seconds / 60).to_string(),
    };
    let prompt = if rule.bot.is_some() {
        rule.prompt
            .split_once(char::is_whitespace)
            .ok_or("缺少任务内容")?
            .1
    } else {
        &rule.prompt
    };
    Ok(json!({
        "id": rule.version.to_string(),
        "kind": rule.kind, "param": param, "prompt": prompt,"source":rule.source,"time":timing(rule),
        "mentions_only":rule.mentions_only, "weekdays":rule.weekdays,
        "bot":rule.bot.as_ref().map(|b|&b.name),
        "model":profile["model"], "url":profile["base_url"], "connection":profile.get("gateway").unwrap_or(&config["selected"])
    }))
}

fn current(s: &Store, kind: &str) -> Result<Option<String>> {
    s.db.query_row(
        "SELECT id FROM wake_rules WHERE kind=? AND enabled IN (1,2)",
        [kind],
        |r| r.get::<_, u64>(0),
    )
    .optional()
    .map_err(error)
    .map(|id| id.map(|v| v.to_string()))
}

pub(in crate::engine) fn rows(s: &Store) -> Result<Vec<Value>> {
    let mut query =
        s.db.prepare(
            "SELECT w.data, w.enabled, w.started, r.at, o.status FROM wake_rules w
         LEFT JOIN wake_runs r ON r.rule=w.id LEFT JOIN ops o ON o.id=r.op
         WHERE w.enabled IN (1,2) ORDER BY w.kind",
        )
        .map_err(error)?;
    let mut rows = query.query([]).map_err(error)?;
    let mut rules = Vec::new();
    while let Some(row) = rows.next().map_err(error)? {
        let rule: Rule =
            serde_json::from_str(&row.get::<_, String>(0).map_err(error)?).map_err(error)?;
        let mut data = details(&rule)?;
        let paused = row.get::<_, u8>(1).map_err(error)? == 2;
        let problem =
            if rule.kind == "watch" && (!local(&rule.path) || !Path::new(&rule.path).is_dir()) {
                Some("监听目录不可用，请重新选择".to_owned())
            } else {
                verify(s, &rule).err()
            };
        data["paused"] = json!(paused);
        data["problem"] = json!(problem);
        data["started"] = json!(row.get::<_, u64>(2).map_err(error)?);
        data["lastAt"] = json!(row.get::<_, Option<u64>>(3).map_err(error)?);
        data["outcome"] = json!(row.get::<_, Option<String>>(4).map_err(error)?);
        rules.push(data);
    }
    Ok(rules)
}

fn change(s: &Store, id: &str, remove: bool) -> Result<()> {
    let id = id.parse::<Id>().map_err(error)?;
    let sql = if remove {
        "DELETE FROM wake_rules WHERE id=? AND enabled IN (1,2)"
    } else {
        "UPDATE wake_rules SET enabled=2 WHERE id=? AND enabled=1"
    };
    if s.db.execute(sql, [id.get()]).map_err(error)? != 1 {
        return Err("任务状态已变化，请刷新列表".into());
    }
    Ok(())
}

// The Windows credential store does not participate in the SQLite transaction.
// Only keep a new credential once publishing and committing the rule succeeded.
#[derive(Default)]
pub(super) struct PendingCredential(Option<Id>);

impl PendingCredential {
    pub(super) fn commit(&mut self) {
        self.0 = None;
    }
}

impl Drop for PendingCredential {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            let _ = gateway::connectors::revoke(id);
        }
    }
}

pub(super) fn dispatch(
    s: &Store,
    op: Id,
    payload: &str,
    credential: &mut PendingCredential,
) -> Result<String> {
    let action = serde_json::from_str(payload).map_err(error)?;
    let mut preview = Value::Null;
    match action {
        PanelAction::List => {}
        PanelAction::Preview { draft } => {
            // A single model turn can save several rules. A rule version
            // must remain unique even when the operation ID is reused.
            let version =
                s.db.query_row(
                    "SELECT MAX(?1, COALESCE(MAX(id), 0) + 1) FROM wake_rules",
                    [op.get()],
                    |row| row.get::<_, u64>(0),
                )
                .map_err(error)?;
            let r = draft.resolve(s, Id::new(version).ok_or("任务版本无效")?)?;
            preview = details(&r)?;
            preview["instructions"] = json!(r.bot.as_ref().map(|b| b.instructions(s)).transpose()?);
            preview["replaces"] = json!(current(s, &r.kind)?);
            stage(s, &r, PANEL_PREVIEW)?;
        }
        PanelAction::Confirm {
            id,
            draft,
            replaces,
            secret,
        } => {
            let id = id.parse::<Id>().map_err(error)?;
            let r = get(s, id, PANEL_PREVIEW)?;
            // Never trust a preview ID alone. Re-resolve the posted form, current
            // authorization, canonical watch path and exact rule being replaced.
            if r != draft.resolve(s, id)? || current(s, &r.kind)? != replaces {
                return Err("任务已变更，请重新预览".into());
            }
            if r.kind == "feishu" {
                let key = secret.as_deref().ok_or("请输入飞书应用密钥")?;
                gateway::connectors::authorize(id, &r.source, &r.path, r.mentions_only, key)?;
                credential.0 = Some(id);
            }
            activate(s, &r)?;
        }
        PanelAction::Pause { id } => change(s, &id, false)?,
        PanelAction::Remove { id } => change(s, &id, true)?,
    }
    let rules = rows(s)?;
    if preview.is_null() {
        publish(s)?;
    }
    Ok(json!({"rules":rules, "preview":preview}).to_string())
}

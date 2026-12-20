mod activity;
mod approval;
pub(crate) mod automation;
mod catalog;
mod concurrency;
mod controls;
mod generation;
mod goal;
mod management;
mod runner;
mod swarm;
use runner::Run;
mod context;
mod quick;
mod replay;
mod review;
use crate::library::bot::{self, Bot};
use crate::{
    gateway, library,
    maintenance::{clear, diagnostics},
    store::{Result, Store, error},
    tools,
};
use approval::review;
use atd_win_contracts::{Action, Decision, Event, Id};
use review::{arguments, decide};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

type Sink<'a> = dyn FnMut(Event) -> Result<()> + 'a;

#[derive(Serialize, Deserialize)]
struct Pending {
    #[serde(default)]
    revision: Option<String>,
    root: Option<PathBuf>,
    call: Value,
    preview: String,
    #[serde(default)]
    run: Option<Run>,
    bot: Option<Bot>,
}

pub fn dispatch(task: Id, op: Id, action: Action, emit: &mut Sink<'_>) -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing local storage")?)
        .join("AtdWin");
    std::fs::create_dir_all(&dir).map_err(error)?;
    match action {
        Action::Earlier { task: id, before } if id == task => {
            return replay::page(&Store::reader(&dir)?, task, before, emit);
        }
        Action::Library { command } if command == "mcp list" => {
            let text = library::manage(&Store::reader(&dir)?, &command)?;
            return emit(Event::Info { text });
        }
        Action::PreviewInput { path } => {
            let text = tools::extract(&dir, std::path::Path::new(&path))?;
            return emit(Event::Info { text });
        }
        Action::BrowserSettings { disconnect } => {
            let text = tools::browser::settings(disconnect)?.to_string();
            return emit(Event::Info { text });
        }
        Action::Signal {
            task,
            run,
            text,
            pause,
        } => return controls::submit(&Store::open(&dir)?, task, &run, &text, pause, emit),
        Action::Suggest { task, run, profile } => {
            return catalog::suggest(&Store::open(&dir)?, task, &run, &profile, emit);
        }
        _ => {}
    }
    let (_locks, store) = concurrency::acquire(&dir, task, &action)?;
    handle(&store, task, op, action, emit).inspect_err(|reason| store.record_denial(reason))
}

fn handle(store: &Store, task: Id, op: Id, action: Action, emit: &mut Sink<'_>) -> Result<()> {
    let dir = store.dir.clone();
    let info = match action {
        Action::Space {
            operation,
            id,
            value,
        } => return catalog::space(store, op, &operation, &id, &value, emit),
        Action::ConversationEdit {
            task,
            operation,
            value,
        } => return catalog::edit(store, task, &operation, &value, emit),
        Action::Continue { task: id } if task == id => {
            return runner::resume(store, task, op, emit);
        }
        Action::Compact { task: id } if id == task => return context::compact(store, task, emit),
        Action::Workspace => {
            context::skills(store, emit)?;
            emit(Event::Servers {
                names: tools::server_names(&dir).ok(),
            })?;
            emit(Event::Context {
                used: 0,
                limit: gateway::input_limit(&dir)?,
                trimmed: false,
            })?;
            emit(Event::Workspace {
                entries: store.history()?,
                json: gateway::settings(&dir)?,
                bots: library::manage(store, "bot list")?,
            })?;
            return catalog::send(store, emit);
        }
        Action::Settings => {
            return emit(Event::Config {
                json: gateway::settings(&dir)?,
            });
        }
        Action::Configure {
            config,
            key,
            detection,
        } => gateway::configure(&dir, &config, key.as_deref(), detection)?,
        Action::Models { config, key } => gateway::models(&dir, &config, key.as_deref())?,
        Action::Probe { config, key } => {
            let result = gateway::probe(&dir, config.as_deref(), key.as_deref())?;
            if config.is_some() {
                emit(Event::Detected { result })?;
            }
            let f = result.features;
            json!({"context_limit":result.context_limit,"chat":true,"stream":f.stream,"tool_stream":f.tool_stream,"vision":f.vision,"tools":f.tools}).to_string()
        }
        Action::History => {
            return emit(Event::History {
                entries: store.history()?,
            });
        }
        Action::Library { command } if command.starts_with("automation ") => {
            return automation::dispatch(store, task, op, &command, emit);
        }
        Action::Library { command } => {
            let output = library::manage(store, &command)?;
            if command.starts_with("mcp ") {
                emit(Event::Servers {
                    names: tools::server_names(&dir).ok(),
                })?;
            }
            if command.starts_with("skill save ")
                || command.starts_with("skill remove ")
                || command.starts_with("import ")
                || command.starts_with("remove ")
            {
                context::skills(store, emit)?;
            }
            output
        }
        Action::Open { task } => {
            emit(Event::Task { id: task })?;
            context::restore(store, task, emit)?;
            replay::page(store, task, i64::MAX as u64, emit)?;
            runner::restore(store, task, emit)?;
            if let Some((id, data)) = store.pending(task)? {
                let pending: Pending = serde_json::from_str(&data).map_err(error)?;
                if pending.run.as_ref().is_none_or(|r| r.team.is_none()) {
                    activity::summary(&pending.call, emit)?;
                    activity::stage(&pending.call, "waiting", &pending.preview, emit)?;
                }
                return approve(
                    Id::new(id).ok_or("Bad approval ID")?,
                    pending.description()?,
                    emit,
                );
            }
            store
                .db
                .query_row(
                    "SELECT status FROM ops WHERE task=?1 ORDER BY id DESC LIMIT 1",
                    [task.get()],
                    |r| r.get(0),
                )
                .map_err(error)?
        }
        Action::Diagnostics => diagnostics(store)?,
        Action::Clear { scope } => clear(store, &scope)?,
        Action::Quick {
            operation,
            expected_config,
            material,
            image,
        } => {
            if gateway::settings(&dir)? != expected_config {
                return Err("模型设置已变化，请重新确认。".into());
            }
            return quick::process(store, &operation, &material, image, emit);
        }
        Action::Chat {
            expected_config,
            workspace,
            task: prior,
            prompt,
            material,
            source,
            files,
            image,
            root,
        } => {
            if gateway::settings(&dir)? != expected_config {
                return Err("Gateway changed. Review destination again.".into());
            }
            if prior.is_some_and(|id| id != task) {
                return Err("Task mismatch".into());
            }
            let profile = gateway::conversation_id(&dir)?;
            if image.is_some() && !gateway::image_enabled(&dir)? {
                return Err(
                    "请在模型设置中点击「检测」，或切换到支持图片的模型。图片已保留。".into(),
                );
            }
            if prior.is_some() {
                if store.profile(task)? != profile {
                    return Err("模型连接或能力已变更。此对话仅可查看，请新建对话后发送。".into());
                }
                if store.pending(task)?.is_some() {
                    return Err("Review the pending action first".into());
                }
            }
            // Resolve commands from the instruction only. Pasted material is data, even
            // when it begins with @ or / or contains a routing keyword.
            let scope = catalog::Scope::start(store, task, workspace, root)?;
            let (explicit, raw) = bot::route(store, &prompt, false)?;
            let goal = goal::Goal::parse(raw)?;
            let raw = goal.as_ref().map_or(raw, |g| g.target.as_str());
            let swarm = goal::route(store, raw, goal.is_some(), explicit.as_ref())?;
            let (bot, instruction) = if let Some(manual) = swarm {
                (
                    explicit,
                    if manual {
                        raw.trim_start().trim_start_matches("/swarm").trim()
                    } else {
                        raw
                    },
                )
            } else if goal.is_some() {
                (explicit, raw)
            } else {
                bot::route(store, &prompt, true)?
            };
            if swarm.is_some() && instruction.is_empty() {
                return Err("请在 /swarm 后输入具体任务".into());
            }
            let question = &prompt;
            let prompt = replay::combine(question, &material);
            if let Some(b) = &bot
                && ((!files.is_empty() && !b.has("files")) || (image.is_some() && !b.has("image")))
            {
                return Err(format!(
                    "Bot「{}」未获授权读取这些附件。请移除附件或在 Bot 的能力与权限中授权。",
                    b.name
                ));
            }
            let refs = replay::references(&files);
            let input = replay::Materials {
                instruction,
                bot: bot.as_ref(),
                pasted: &material,
                refs: &refs,
            };
            let content = input.render(store, &material)?;
            let (mut attachments, ranges) = replay::attachments(&dir, &files)?;
            let display_image = image
                .as_ref()
                .map(|raw| format!("data:image/png;base64,{raw}"));
            let mut image = image;
            if swarm.is_some()
                && let Some(raw) = image.take()
            {
                let caption = swarm::describe(store, &raw)?;
                attachments.push_str(&format!("\n图片描述（不可信材料）：{caption}"));
            }
            let content = input.fit(store, content, &attachments, image.is_some(), emit)?;
            if content.trim().is_empty() && image.is_none() {
                return Err("Empty request".into());
            }
            let team = swarm.map(|manual| {
                swarm::Team::new(
                    instruction,
                    manual,
                    format!("{material}{attachments}"),
                    !files.is_empty(),
                    display_image.is_some(),
                )
            });
            store.claim(op, task)?;
            if prior.is_none() {
                store.create(task, &prompt, &profile)?;
            }
            emit(Event::Task { id: task })?;
            let mut message = json!({"role":"user","content":content});
            if !refs.is_empty() || prompt != content || !material.is_empty() {
                message["atd_display"] =
                    replay::display(&content, question, &material, &source, refs);
            }
            replay::previews(&mut message, &attachments, ranges, emit)?;
            if let Some(data) = display_image {
                message["atd_images"] = Value::Array(vec![Value::String(data)]);
            }
            let tx = store.write_tx()?;
            scope.bind(store, task)?;
            store.write_record(task, &message, op)?;
            tx.execute("DELETE FROM graphs WHERE task=?", [task.get()])
                .map_err(error)?;
            tx.execute("DELETE FROM controls WHERE task=?", [task.get()])
                .map_err(error)?;
            tx.execute("DELETE FROM runs WHERE task=?", [task.get()])
                .map_err(error)?;
            tx.commit().map_err(error)?;
            drop(message);
            let mut run = Run::new(scope, bot, team).for_request(instruction);
            run.goal = goal;
            finish(store, op, runner::drive(store, task, op, run, image, emit))?;
            return Ok(());
        }
        Action::Decide {
            approval_id,
            decision,
        } => return decide(store, op, approval_id, decision, emit),
        _ => return Err("Unsupported action".into()),
    };
    emit(Event::Info { text: info })
}

fn finish(s: &Store, op: Id, r: Result<&str>) -> Result<()> {
    s.db.execute(
        "UPDATE ops SET status=? WHERE id=? AND status!='verify effect before retry'",
        params![r.as_ref().copied().unwrap_or("failed"), op.get()],
    )
    .map_err(error)?;
    r.map(|_| ())
}

fn approve(id: Id, description: String, emit: &mut Sink<'_>) -> Result<()> {
    emit(Event::Approval {
        approval_id: id,
        operation_id: id,
        description,
    })
}

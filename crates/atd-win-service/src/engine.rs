mod activity;
mod approval;
pub(crate) mod automation;
mod catalog;
pub(crate) mod code;
mod concurrency;
mod controls;
mod generation;
mod goal;
mod images;
mod management;
mod member;
mod runner;
mod swarm;
mod workflow;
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
    let dir = crate::config::prepare()?;
    match action {
        Action::Earlier { task: id, before } if id == task => {
            return replay::page(&Store::reader(&dir)?, task, before, emit);
        }
        Action::Library { command } if matches!(command.as_str(), "mcp list" | "skill list") => {
            let text = library::manage(&Store::reader(&dir)?, &command)?;
            return emit(Event::Info { text });
        }
        Action::WorkspaceBranch { id } => {
            return catalog::branch(&Store::reader(&dir)?, &id, emit);
        }
        Action::PreviewInput { path } => {
            let text = tools::attachment::input(&dir, std::path::Path::new(&path))?;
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
    let turn = matches!(
        action,
        Action::Chat { .. } | Action::Decide { .. } | Action::Continue { .. }
    );
    handle(&store, task, op, action, emit).inspect_err(|reason| store.record_denial(reason))?;
    if turn {
        message_time(&store, op, emit)?;
    }
    Ok(())
}

fn message_time(store: &Store, op: Id, emit: &mut Sink<'_>) -> Result<()> {
    if let Some((task, at)) = store.operation_message_time(op)? {
        emit(Event::MessageTime {
            id: task.to_string(),
            at,
        })?;
    }
    Ok(())
}

fn handle(store: &Store, task: Id, op: Id, action: Action, emit: &mut Sink<'_>) -> Result<()> {
    let dir = store.dir.clone();
    let info = match action {
        Action::Member { task: id, data } if id == task => member::respond(store, task, &data)?,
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
                flows: library::flow::list(store)?,
            })?;
            return catalog::send(store, emit);
        }
        Action::Settings => {
            return emit(Event::Config {
                json: gateway::settings(&dir)?,
            });
        }
        Action::SelectModel {
            name,
            connection,
            local_only,
        } => gateway::select_model(&dir, name, &connection, local_only)?,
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
        Action::StopTurn {
            task: id,
            operation,
        } if task == id => {
            return runner::stop(store, task, operation, op);
        }
        Action::Open { task } => return replay::open(store, task, emit),
        Action::Diagnostics => diagnostics(store)?,
        Action::Clear { scope } => clear(store, &scope)?,
        Action::Quick {
            operation,
            material,
            image,
            ..
        } => {
            return quick::process(store, &operation, &material, image, emit);
        }
        Action::Chat {
            supersedes,
            workspace,
            task: prior,
            prompt,
            material,
            source,
            files,
            image,
            root,
            ..
        } => {
            if prior.is_some_and(|id| id != task) {
                return Err("Task mismatch".into());
            }
            let profile = gateway::conversation_id(&dir)?;
            if image.is_some() && !gateway::image_enabled(&dir)? {
                return Err(
                    "请在模型设置中开启图片输入，或切换到支持图片的模型。图片已保留。".into(),
                );
            }
            if prior.is_some() {
                store.profile(task)?;
                if store.pending(task)?.map(|(id, _)| id) != supersedes.map(Id::get) {
                    return Err("审批状态已变化，请重新打开对话。".into());
                }
            }
            // Resolve commands from the instruction only. Pasted material is data, even
            // when it begins with @ or / or contains a routing keyword.
            let scope = catalog::Scope::start(store, task, workspace, root)?;
            let flow = library::flow::route(store, &prompt)?;
            let (bot, instruction, goal, swarm) = if let Some((_, demand)) = &flow {
                (None, demand.as_str(), None, Some(true))
            } else {
                swarm::resolve(store, &prompt, !files.is_empty(), image.is_some())?
            };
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
            let mut team = swarm.map(|manual| {
                swarm::Team::new(
                    instruction,
                    manual,
                    material.clone(),
                    !files.is_empty(),
                    image.is_some(),
                )
            });
            if let (Some(team), Some((graph, _))) = (&mut team, &flow) {
                team.fixed(store, graph.clone())?;
            }
            let refs = replay::references(&files);
            let input = replay::Materials {
                instruction,
                bot: bot.as_ref(),
                pasted: &material,
                refs: &refs,
            };
            let content = if flow.is_some() {
                Some(replay::combine(instruction, &material))
            } else {
                input.render(store, &material)?
            };
            let (mut attachments, ranges) = replay::attachments(&dir, &files)?;
            let display_image = image
                .as_ref()
                .map(|raw| format!("data:image/png;base64,{raw}"));
            let mut image = image;
            if image.is_some()
                && (swarm.is_some() || gateway::separate_vision(&dir)?)
                && let Some(raw) = image.take()
            {
                let caption = swarm::describe(store, &raw)?;
                attachments.push_str(&format!("\n图片描述（不可信材料）：{caption}"));
            }
            let content = input.fit(store, content, &attachments, image.is_some(), emit)?;
            if content.trim().is_empty() && image.is_none() {
                return Err("Empty request".into());
            }
            if let Some(t) = &mut team {
                t.materials.push_str(&attachments);
            }
            let mut message = json!({"role":"user","content":content});
            if !refs.is_empty() || prompt != content || !material.is_empty() {
                message["atd_display"] =
                    replay::display(&content, question, &material, &source, refs);
            }
            let previews = replay::previews(&mut message, &attachments, ranges);
            if let Some(data) = display_image {
                message["atd_images"] = Value::Array(vec![Value::String(data)]);
            }
            let tx = store.write_tx()?;
            store.claim(op, task)?;
            if prior.is_some() {
                store.set_profile(task, &profile)?;
                store.replace_run(task, supersedes)?;
            } else {
                store.create(task, &prompt, &profile)?;
            }
            scope.bind(store, task)?;
            store.write_record(task, &message, op)?;
            tx.commit().map_err(error)?;
            drop(message);
            message_time(store, op, emit)?;
            emit(Event::Task { id: task })?;
            for preview in previews {
                emit(preview)?;
            }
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

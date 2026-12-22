use super::*;
use std::fs::{File, OpenOptions};

fn lock_file(path: PathBuf) -> Result<File> {
    OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(error)
}

// Each request has its own service process. Keep maintenance and gateway changes
// exclusive, but serialize model turns only against the same conversation.
pub(super) fn acquire(dir: &Path, task: Id, action: &Action) -> Result<(Option<File>, Store)> {
    let gate = lock_file(dir.join("active.lock"))?;
    let metadata = matches!(
        action,
        Action::ConversationEdit { .. } | Action::Workspace | Action::SelectModel { .. }
    ) || matches!(action, Action::Space { operation, .. } if operation == "select");
    let shared = metadata
        || matches!(
            action,
            Action::Chat { .. }
                | Action::StopTurn { .. }
                | Action::Open { .. }
                | Action::Continue { .. }
                | Action::Decide { .. }
                | Action::Compact { .. }
                | Action::Member { .. }
                | Action::Quick { .. }
        );
    // A reviewed gateway change uses the same exclusive gate as Settings.
    // Decide resolves a persisted approval, never a tool name supplied by the UI.
    let management = if let Action::Decide {
        approval_id,
        decision: Decision::Once,
        ..
    } = action
    {
        let raw: String = Store::reader(dir)?
            .db
            .query_row(
                "SELECT data FROM approvals WHERE id=?",
                [approval_id.get()],
                |row| row.get(0),
            )
            .map_err(error)?;
        let pending: Pending = serde_json::from_str(&raw).map_err(error)?;
        let (name, args) = arguments(&pending.call)?;
        name == "piu_settings" && args["area"] == "model" && args["action"] != "list"
    } else {
        false
    };
    // Serialize entry against a Full turn changing its shared lock to exclusive.
    let entry = lock_file(dir.join("active-upgrade.lock"))?;
    entry
        .try_lock_shared()
        .map_err(|_| "正在切换模型连接，请稍后重试")?;
    if shared && !management {
        gate.try_lock_shared()
            .map_err(|_| "正在更新应用设置，请稍后重试")?;
    } else {
        gate.try_lock()
            .map_err(|_| "请等待运行中的会话结束后再修改设置")?;
    }
    drop(entry);
    match action {
        Action::Chat {
            expected_config, ..
        }
        | Action::Quick {
            expected_config, ..
        } => {
            gateway::pin(dir, Some(expected_config))?;
        }
        Action::Continue { .. }
        | Action::Compact { .. }
        | Action::Member { .. }
        | Action::Decide { .. }
            if !management =>
        {
            gateway::pin(dir, None)?
        }
        _ => {}
    }
    let mut store = Store::open(dir)?;
    store.active_gate = Some(gate);
    if matches!(action, Action::SelectModel { .. }) {
        let lock = lock_file(dir.join("model-selection.lock"))?;
        lock.lock().map_err(error)?;
        return Ok((Some(lock), store));
    }
    if metadata || matches!(action, Action::Member { .. }) {
        return Ok((None, store));
    }
    let conversation = if shared {
        // A decision envelope carries a fresh request id. Resolve the actual
        // conversation from the persisted approval before claiming its lock.
        let id = match action {
            Action::Decide { approval_id, .. } => store
                .db
                .query_row(
                    "SELECT task FROM approvals WHERE id=?",
                    [approval_id.get()],
                    |row| row.get::<_, u64>(0),
                )
                .map_err(error)?,
            Action::Open { task } => task.get(),
            _ => task.get(),
        };
        let lock = lock_file(dir.join(format!("conversation-{id}.lock")))?;
        lock.try_lock().map_err(|_| "此会话正在运行")?;
        store
            .db
            .execute(
                "UPDATE ops SET status='interrupted' WHERE task=? AND status='active'",
                [id],
            )
            .map_err(error)?;
        Some(lock)
    } else {
        store
            .db
            .execute(
                "UPDATE ops SET status='interrupted' WHERE status='active'",
                [],
            )
            .map_err(error)?;
        None
    };
    Ok((conversation, store))
}

// Only called on the direct tool path. On failure the entire turn must end
// before another model request is possible. Keep entry closed across unlock.
pub(super) fn exclusive(s: &Store) -> Result<()> {
    let gate = s.active_gate.as_ref().ok_or("缺少会话锁")?;
    let entry = lock_file(s.dir.join("active-upgrade.lock"))?;
    entry
        .try_lock()
        .map_err(|_| "请等待运行中的会话结束后再修改设置")?;
    gate.unlock().map_err(error)?;
    gate.try_lock()
        .map_err(|_| "请等待运行中的会话结束后再修改设置")?;
    // The caller revalidates its original revision against the live settings
    // before it can change any connection under the exclusive gate.
    gateway::unpin()
}

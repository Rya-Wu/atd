use super::*;
impl Worker {
    pub(super) fn verify(&self, s: &Store, bot: &Bot, fixed: bool) -> Result<()> {
        if fixed && self.source.is_empty() {
            // An explicitly selected graph worker routes to its own model within
            // the active connection. Source grants remain bound to the original profile.
            bot.unchanged(s)
        } else {
            bot.current(s)
        }
    }
}
pub(in crate::engine) fn validate(s: &Store, run: &Run, args: &Value) -> Result<()> {
    let w = worker(run, args)?;
    let plan = run.team.as_ref().and_then(|t| t.flow.as_ref());
    if let Some(b) = &w.bot {
        w.verify(s, b, plan.is_some())?;
    }
    if let Some(p) = plan
        && let Some(j) = p.delivery(args["index"].as_u64().ok_or("未知节点")? as usize)
        && automation::sender(s, &p.graph.nodes[j].job)? != w.label
    {
        return Err("发送授权已变化，请拒绝后重新发起。".into());
    }
    if w.source.is_empty() {
        return Ok(());
    }
    let b = w.bot.as_ref().ok_or("未绑定来源")?;
    if automation::source_label(s, &w.source)? != w.label
        || !automation::sources(s)?.contains(&(w.source.clone(), b.name.clone()))
    {
        return Err("来源授权已变更".into());
    }
    Ok(())
}
pub(super) fn worker<'a>(run: &'a Run, args: &Value) -> Result<&'a Worker> {
    run.team
        .as_ref()
        .and_then(|t| t.workers.get(args["index"].as_u64()? as usize))
        .filter(|w| w.state == "approval")
        .ok_or_else(|| "审批已过期".into())
}

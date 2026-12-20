use super::*;
pub(super) fn schemas(s: &Store, task: Id, run: &Run) -> Result<Vec<Value>> {
    let mut schemas = Vec::new();
    let bot = run.bot.as_ref();
    if gateway::tools_enabled(&s.dir)? {
        if bot.is_none_or(|b| {
            b.has("tools")
                || b.has("shell")
                || b.has("web")
                || b.has("browser")
                || !b.mcp.is_empty()
        }) {
            schemas = tools::schemas(
                &s.dir,
                run.scope.root.as_deref(),
                task.get(),
                bot.map(|b| b.mcp.as_slice()),
            )?;
        }
        if schemas.iter().any(|v| v["function"]["name"] == "read_file") {
            schemas.push(batch::schema());
        }
        schemas.push(crate::checklist::schema());
        schemas.push(gateway::agents::spawn_schema());
        schemas.push(activity::document_schema());
        schemas.push(tools::attachment::schema());
        schemas.push(management::schema());
        schemas.extend(library::memory_schema(s)?);
        schemas.retain(|v| {
            let name = v["function"]["name"].as_str().unwrap_or_default();
            name != "knowledge" && bot.is_none_or(|b| b.enables(name))
        });
    }
    Ok(schemas)
}

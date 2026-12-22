use super::*;
pub(in crate::engine) fn schemas(s: &Store, task: Id, run: &Run) -> Result<Vec<Value>> {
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
        schemas.push(crate::checklist::schema());
        schemas.push(gateway::agents::spawn_schema());
        schemas.push(activity::document_schema());
        schemas.push(tools::attachment::schema());
        if gateway::image_generator(&s.dir)? {
            schemas.extend(images::schemas());
        }
        schemas.push(workflow::schema());
        schemas.extend(swarm::members::schemas(&run.members));
        schemas.push(management::schema());
        schemas.extend(management::specialized());
        schemas.extend(library::memory_schema(s)?);
        schemas.retain(|v| {
            let name = v["function"]["name"].as_str().unwrap_or_default();
            bot.is_none_or(|b| b.enables(name))
        });
        let batch_available = bot.is_none_or(|b| b.enables("batch_read"))
            && schemas.iter().any(|v| {
                matches!(
                    v["function"]["name"].as_str(),
                    Some("read_file" | "list_directory" | "web_search")
                )
            });
        if batch_available {
            let batch = batch::schema(&schemas, run.scope.policy(s)?);
            schemas.insert(0, batch);
        }
        if bot.is_none_or(|b| b.enables("code_mode")) {
            code::advertise(&mut schemas, &run.code, false);
            code::custom::advertise(s, run, &mut schemas)?;
        }
    }
    Ok(schemas)
}

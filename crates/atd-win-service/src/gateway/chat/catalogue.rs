use super::{Cow, Result, Value};

fn size<T: serde::Serialize + ?Sized>(value: &T) -> Result<usize> {
    serde_json::to_vec(value)
        .map(|bytes| bytes.len())
        .map_err(|_| "Invalid tools".into())
}

// Budget only tools already authorized by the task broker. A large MCP
// catalogue or script description must not displace basic workspace access.
pub(super) fn fit_tools(
    tools: &[Value],
    room: usize,
    prior: usize,
) -> Result<(usize, Cow<'_, [Value]>)> {
    let preferred = room.saturating_sub(prior);
    let full = size(tools)?;
    if full <= preferred {
        return Ok((full, Cow::Borrowed(tools)));
    }
    let core = [
        "code_wait",
        "read_file",
        "grep",
        "write_file",
        "run_terminal",
        "edit_file",
        "add_tool",
    ];
    let (required, optional): (Vec<&Value>, Vec<&Value>) = tools.iter().partition(|t| {
        t["function"]["name"]
            .as_str()
            .is_some_and(|name| core.contains(&name))
    });
    let mut selected: Vec<Value> = required.into_iter().cloned().collect();
    let mut bytes = size(&selected)?;
    if bytes > preferred {
        // Keep every parameter, type, constraint and required key intact.
        for tool in &mut selected {
            if let Some(function) = tool["function"].as_object_mut()
                && function["name"] != "code_wait"
            {
                function.remove("description");
            }
        }
        bytes = size(&selected)?;
    }
    if bytes > room {
        return Err("compact_required".into());
    }
    // A small deficit can be recovered from older history. fit_history will
    // request compaction if a complete earlier turn no longer fits.
    for tool in optional {
        let next = bytes + usize::from(!selected.is_empty()) + size(tool)?;
        if next <= preferred {
            selected.push(tool.clone());
            bytes = next;
        }
    }
    Ok((bytes, Cow::Owned(selected)))
}

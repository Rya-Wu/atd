use super::*;
#[derive(Default)]
pub(in crate::engine) struct Records {
    plan: Option<Value>,
    messages: Vec<Value>,
    events: Vec<Event>,
}

impl Records {
    pub(in crate::engine) fn save(self, s: &Store, task: Id, op: Id) -> Result<Vec<Event>> {
        if let Some(steps) = self.plan {
            crate::checklist::save(s, task, &steps)?;
        }
        s.write_records(task, &self.messages, op)?;
        Ok(self.events)
    }

    pub(in crate::engine) fn append(
        &mut self,
        run: &mut Run,
        call: &Value,
        outcome: Result<String>,
    ) -> Result<()> {
        let (name, args) = arguments(call)?;
        let shell = matches!(name, "run_terminal" | "bash" | "powershell");
        let exit = if shell {
            outcome.as_deref().ok().and_then(shell_exit)
        } else {
            None
        };
        let (state, result) = match outcome {
            Ok(text) if shell => match exit {
                Some(0) => ("done", text),
                Some(_) => {
                    run.command_failed(name, &args);
                    ("error", text)
                }
                None => ("error", text),
            },
            Ok(text)
                if matches!(name, "mcp_call" | "web_search")
                    && text.starts_with(tools::mcp::TOOL_ERROR) =>
            {
                ("error", text)
            }
            Ok(text) => ("done", text),
            Err(reason) => ("error", format!("工具错误：{reason}")),
        };
        if let Some(path) = args["path"].as_str() {
            if name == "edit_file" && state == "error" {
                run.failed_edits.insert(path.to_owned());
            } else if matches!(name, "edit_file" | "write_file") && state == "done" {
                run.failed_edits.remove(path);
            }
        }
        let mut details = activity::details(call, state);
        let result = if state == "done"
            && (matches!(name, "attach_image" | "generate_image" | "edit_image")
                || name == "browser" && args["action"] == "screenshot")
        {
            details["image"] = Value::String(result);
            "图片已附在当前对话中。".to_string()
        } else {
            result
        };
        let mut tool_call = call.clone();
        if name == "todo_plan"
            && state == "done"
            && let Some(steps) = tool_call
                .as_object_mut()
                .and_then(|obj| obj.remove("atd_plan"))
        {
            details["input"] = json!({"steps":steps}).to_string().into();
            self.plan = Some(steps);
        }
        if let Some(steps) = tool_call
            .as_object_mut()
            .and_then(|obj| obj.remove("atd_steps"))
        {
            details["steps"] = steps;
        }
        let summary = tool_call
            .as_object_mut()
            .and_then(|obj| obj.remove("atd_summary"));
        let nested = run.code.capture(call, state, &result)?;
        if !matches!(name, "code_mode" | "code_wait") {
            run.observe_result(name, &args, state, exit, &result);
        }
        run.steps += 1;
        run.recap.tool_count += 1;

        let mut action = json!({"role":"assistant","content":null,"tool_calls":[tool_call],"atd_summary":summary});
        let mut record = json!({"role":"tool","tool_call_id":call["id"],"content":result});
        // Keep the full audit log. Only the compact script output and direct
        // evidence of effects should consume the model's context window.
        if nested && !effect(name, &args) {
            action["atd_code_inner"] = json!(true);
            record["atd_code_inner"] = json!(true);
        }
        self.messages.push(action);
        // Keep binary deliveries out of the text log and model context.
        if let Some(image) = details.as_object_mut().and_then(|v| v.remove("image")) {
            record["atd_image"] = image;
        }
        record["atd_activity"] = details;
        self.events.push(activity::recorded(&record)?);
        self.messages.push(record);
        Ok(())
    }
}

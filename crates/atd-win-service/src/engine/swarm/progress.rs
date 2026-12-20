use super::*;

impl Team {
    pub(in crate::engine) fn bind(&mut self, op: Id) {
        self.operation = op.to_string();
        if self.id.is_empty() {
            self.id = format!("swarm-{op}");
        }
    }

    pub(in crate::engine) fn publish(
        &self,
        s: &Store,
        task: Id,
        emit: &mut Sink<'_>,
    ) -> Result<()> {
        let phase = if self.workers.is_empty() {
            "planning"
        } else {
            "running"
        };
        self.graph(s, task, phase, emit)
    }

    pub(in crate::engine) fn steer(&mut self, target: Option<usize>, note: &str) -> Result<()> {
        if let Some(index) = target {
            let worker = self.workers.get_mut(index).ok_or("分支不存在")?;
            worker.revision += 1;
            worker.guidance = excerpt(&format!("{}\n用户补充：{note}", worker.guidance), 8192);
            worker.revise(&self.goal, note);
            self.events
                .push(format!("{} · 已接收补充要求", worker.name));
        } else {
            self.goal.push_str(&format!("\n用户补充：{note}"));
            for worker in &mut self.workers {
                worker.revise(&self.goal, note);
            }
            self.events.push("协调员已更新任务要求".into());
        }
        self.review.clear();
        self.review_skipped = false;
        Ok(())
    }
}

impl Worker {
    fn revise(&mut self, goal: &str, note: &str) {
        // A correction is neither permission to retry a failed call nor a
        // way to revive a denied source. Recheck policy before every rerun.
        if matches!(self.state.as_str(), "skipped" | "approval") {
            return;
        }
        let revoked =
            !self.source.is_empty() && !wants(&format!("{goal}{}", self.guidance), &self.source);
        if self.state == "error" && !revoked {
            return;
        }
        self.state = if revoked { "skipped" } else { "queued" }.into();
        self.result.clear();
        self.tasks.clear();
        if let Some(step) = self
            .activity
            .last_mut()
            .filter(|step| step.state == "working")
        {
            step.state = "skipped".into();
            step.output = "任务要求已更新".into();
        }
        self.log("补充要求", "done", "", note);
    }

    pub(super) fn checklist(&self) -> Vec<Value> {
        if !self.tasks.is_empty() {
            return self.tasks.clone();
        }
        // With no model-authored plan, show observable execution milestones.
        // Never derive percentages from elapsed time or generated token count.
        let started = self
            .activity
            .iter()
            .rev()
            .find(|step| matches!(step.name.as_str(), "接收分工" | "补充要求"))
            .is_some_and(|step| step.name == "接收分工");
        let mut steps = vec![json!({"text": "接收分工", "done": started})];
        if started {
            for step in self
                .activity
                .rsplit(|s| s.name == "接收分工")
                .next()
                .unwrap_or_default()
            {
                if matches!(
                    step.name.as_str(),
                    "find_files" | "search_text" | "read_file"
                ) {
                    let label = if step.name == "read_file" {
                        "读取文件"
                    } else if step.name == "search_text" {
                        "搜索文件内容"
                    } else {
                        "查找文件"
                    };
                    steps.push(json!({"text":label,"done":step.state=="done"}));
                }
            }
        }
        steps.push(json!({"text": self.task, "done": self.state == "done"}));
        steps
    }
}

impl Worker {
    pub(super) fn log(&mut self, name: &str, state: &str, input: &str, output: &str) {
        if self.activity.len() >= 24 {
            self.activity.remove(0);
        }
        self.activity.push(Activity {
            name: name.into(),
            state: state.into(),
            input: excerpt(input, 512),
            output: excerpt(output, 1536),
        });
    }

    pub(super) fn summary(&mut self, text: &str, state: &str) {
        if self
            .activity
            .last()
            .is_some_and(|step| step.name == "summary" && step.state == "working")
        {
            self.activity.pop();
        }
        self.log("summary", state, "", text);
    }
}

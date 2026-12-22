use super::Work;

fn mentions(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| text.contains(p))
}

impl Work {
    pub(super) fn request(instruction: &str) -> Self {
        let request = instruction.trim();
        let text = request[..request.floor_char_boundary(1200)].to_ascii_lowercase();
        let explicit = mentions(
            &text,
            &[
                "implement ",
                "edit ",
                "editing ",
                "modify ",
                "refactor ",
                "fix ",
                "patch ",
                "实现",
                "改动",
                "修改",
                "修复",
                "开发",
                "重构",
            ],
        );
        let code = mentions(
            &text,
            &[
                "code",
                "file",
                "repository",
                "repo ",
                "workspace",
                "bug",
                "function",
                "代码",
                "文件",
                "仓库",
                "工作区",
                "函数",
                "接口",
                "项目",
            ],
        );
        let other = mentions(
            &text,
            &[
                "read-only task",
                "read only task",
                "do not modify",
                "do not change",
                "without editing",
                "do not edit code",
                "do not edit files",
                "do not edit the",
                "do not edit this",
                "do not edit any",
                "read-only review",
                "只给建议",
                "仅解释",
                "不要编辑",
                "do not write",
                "do not implement",
                "don’t edit",
                "don't edit",
                "no changes",
                "review the",
                "explain ",
                "只需要",
                "仅查看",
                "不改",
                "先分析",
                "只看",
                "禁止",
                "别改",
                "review only",
                "explain only",
                "plan only",
                "只读",
                "分析一下",
                "仅分析",
                "只分析",
                "不要改",
                "不要修",
                "先别",
                "不修改",
                "仅方案",
                "仅审查",
            ],
        );
        let skip = mentions(
            &text,
            &[
                "skip tests",
                "skip the tests",
                "without tests",
                "without running tests",
                "do not run tests",
                "don't run tests",
                "no tests required",
                "no tests needed",
                "不跑测试",
                "不用测试",
                "无需测试",
                "不需要测试",
                "跳过测试",
                "不要测试",
                "不必测试",
                "不要跑测试",
                "不用跑测试",
                "不要运行测试",
                "无需运行测试",
                "先别测试",
            ],
        );
        let tests_required = !skip
            && (text.contains("测试")
                || text
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|word| {
                        matches!(
                            word,
                            "test"
                                | "tests"
                                | "testing"
                                | "pytest"
                                | "unittest"
                                | "vitest"
                                | "jest"
                        )
                    }));
        let verify = mentions(&text, &["verify", "check ", "验证", "检查"]);
        Self {
            request_text: request.to_owned(),
            read_only: other,
            validation: super::Validation {
                tests_required,
                pytest: tests_required
                    && text.split_ascii_whitespace().any(|word| word == "pytest"),
                ..Default::default()
            },
            implementation: explicit
                && code
                && !other
                && !crate::engine::code::custom::requested(request),
            needs_check: tests_required || verify,
            ..Self::default()
        }
    }
}

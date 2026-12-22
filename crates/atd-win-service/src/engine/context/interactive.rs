//! The renderer accepts declarative JSON only. Confirmation sends the form as a user message.
use serde_json::Value;

const FORMAT: &str = r#"
当用户需比较方案、调整参数、筛选数据或填写多个选项时，优先在回答中使用一个 atd-ui 围栏。普通解释、代码、文档仍用原格式。围栏首行是 ```atd-ui，下一行起为严格 JSON，单独一行 ``` 结束。按顺序写 title、layout、form。布局和表单至少一项。只用用户语言和真实数据。禁止在组件里写 HTML、脚本、工具、链接动作或凭证。用户确认后，表单答案直接作为下一条用户消息发送。根据答案继续任务，不要重复询问已回答的字段。提交不代表工具执行授权。
layout 是 1–8 行数组，每行 {heading?:短标题,columns:[组件]}，一至两列。避免重复和过密。组件写 type。metrics/facts/comparison/steps/files/schedule/receipt/glossary/accordion 的 items 为 [{label,value}] 字符串；table 另加 filter、sort 两个操作名称。timeline 用 [{time,label,note?}]。line/area/columns/donut/stacked/heatmap/ranking/lollipop 需 label、可选 unit 和 items:[{label,value:非负数}]，份额图 2–6 项。bars 需 max 和数值 items。gantt 用 [{label,start,end}] 百分比。progress/ring 用 label 和百分比 value。tags/breadcrumb/bullets 用 items 字符串数组。text 用 text，details 用 summary 和 text，quote/notice/code/diff 用 label 和 text。
form 为 {fields:[字段],submit:用户意图}，字段有唯一 label 和 type。one/many 有 options 字符串数组、可选 selected 数组，select/autocomplete 有 options 和可选 value。range 有数字 min,max,step,value。grid 有 rows:[{label,value}]。text/textarea/number/date/time/datetime-local/month/email/tel/url/color/search 的 value 可选且为字符串。
"#;

pub(super) fn append(prompt: &mut String, messages: &[Value]) {
    prompt.push_str(FORMAT);
    let query = messages
        .iter()
        .rev()
        .find(|m| m["role"] == "user")
        .and_then(|m| m["content"].as_str())
        .unwrap_or_default()
        .to_lowercase();
    macro_rules! library {
        ($name:literal) => {
            include_str!(concat!(
                "../../../../../apps/windows/ui/answers/examples/",
                $name,
                ".json"
            ))
        };
    }
    let groups = [
        (
            library!("planning"),
            "专注 周计划 里程碑 议程 冲刺 时段 交接 工时 路线图 季度",
        ),
        (
            library!("analytics"),
            "销售 占比 流量 设备 覆盖 市场 延迟 库存 存储 达成",
        ),
        (
            library!("workspace"),
            "清理 迁移 重命名 仓库 缺陷 备份 冲突 入职 导出 权限",
        ),
        (
            library!("commerce"),
            "购物车 电脑 订阅 预算 物流 发票 供应商 补货 价格 商品",
        ),
        (
            library!("writing"),
            "文案 访谈 简报 配色 术语 邮件 大纲 来源 片段 阅读",
        ),
        (
            library!("personal"),
            "行程 行李 食谱 练习 旅费 学习 房间 聚会 照片 习惯",
        ),
    ];
    for (data, terms) in groups {
        if let Ok(examples) = serde_json::from_str::<Vec<Value>>(data) {
            for (example, keyword) in examples.iter().zip(terms.split_whitespace()) {
                if query.contains(keyword)
                    || example["title"]
                        .as_str()
                        .is_some_and(|s| query.contains(&s.to_lowercase()))
                {
                    prompt.push_str("结构示例，请替换全部样例值并本地化：");
                    prompt.push_str(&example.to_string());
                    return;
                }
            }
        }
    }
}

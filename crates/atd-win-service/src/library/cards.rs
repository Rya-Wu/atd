//! A package is only data. Neither imports nor invocations can request tools.
use super::{Result, Store, error, get, put, split};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Package {
    kind: String,
    name: String,
    version: u32,
    title: String,
    #[serde(default)]
    parameters: Vec<String>,
    choices: Vec<Choice>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    label: String,
    result: String,
}

fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

fn valid_label(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 160 && !text.contains(char::is_control)
}

fn parse(text: &str) -> Result<Package> {
    let card: Package = serde_json::from_str(text).map_err(error)?;
    let mut labels = BTreeSet::new();
    let mut params = BTreeSet::new();
    if !matches!(card.kind.as_str(), "plugin" | "app")
        || !identifier(&card.name)
        || card.version == 0
        || !valid_label(&card.title)
        || !(1..=12).contains(&card.choices.len())
        || card.parameters.len() > 8
        || card
            .parameters
            .iter()
            .any(|p| !identifier(p) || !params.insert(p))
        || card.choices.iter().any(|c| {
            !valid_label(&c.label)
                || !labels.insert(&c.label)
                || c.result.trim().is_empty()
                || c.result.len() > 4096
                || c.result.contains('\0')
        })
    {
        return Err("Invalid app or plugin name, version, parameters or choices".into());
    }
    for choice in &card.choices {
        render(&choice.result, &card.parameters, &BTreeMap::new())?;
    }
    Ok(card)
}

fn current(store: &Store, name: &str) -> Result<Option<Package>> {
    get(store, "app", name)?
        .or(get(store, "plugin", name)?)
        .map(|raw| parse(&raw))
        .transpose()
}

fn save(store: &Store, pkg: &Package) -> Result<String> {
    let encoded = serde_json::to_string(pkg).map_err(error)?;
    put(store, &pkg.kind, &pkg.name, &encoded)?;
    Ok(format!(
        "{} {} v{} · {}",
        pkg.kind, pkg.name, pkg.version, pkg.title
    ))
}

pub(super) fn install(store: &Store, text: &str) -> Result<String> {
    let card = parse(text)?;
    let tx = store.db.unchecked_transaction().map_err(error)?;
    if let Some(old) = current(store, &card.name)? {
        if old.kind != card.kind || old.version >= card.version {
            return Err("Use the same package type and a higher version".into());
        }
        put(
            store,
            "card_previous",
            &card.name,
            &serde_json::to_string(&old).map_err(error)?,
        )?;
    }
    let status = save(store, &card)?;
    tx.commit().map_err(error)?;
    Ok(status)
}

pub(super) fn rollback(store: &Store, name: &str) -> Result<String> {
    let tx = store.db.unchecked_transaction().map_err(error)?;
    let raw = get(store, "card_previous", name)?.ok_or("No previous version")?;
    let previous = parse(&raw)?;
    let active = current(store, name)?.ok_or("Missing active version")?;
    if previous.kind != active.kind || previous.name != name || previous.version >= active.version {
        return Err("Mismatched rollback package".into());
    }
    let status = save(store, &previous)?;
    store
        .db
        .execute(
            "DELETE FROM library WHERE kind='card_previous' AND name=?1",
            params![name],
        )
        .map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(status)
}

// A single pass keeps user values literal, even when they contain template syntax.
fn render(
    template: &str,
    parameters: &[String],
    values: &BTreeMap<String, String>,
) -> Result<String> {
    let mut output = String::new();
    let mut rest = template;
    while let Some((start, tail)) = rest.split_once("{{") {
        let (expr, end) = tail.split_once("}}").ok_or("Unclosed template argument")?;
        let (name, op) = expr.split_once('|').unwrap_or((expr, ""));
        if !(parameters.is_empty() && name == "input" || parameters.iter().any(|p| p == name)) {
            return Err(format!("Unknown card parameter: {name}"));
        }
        let value = values.get(name).map(String::as_str).unwrap_or_default();
        let expanded = match op {
            "" => value.into(),
            "upper" => value.to_uppercase(),
            "lower" => value.to_lowercase(),
            "trim" => value.trim().into(),
            "chars" => value.chars().count().to_string(),
            "lines" => value.lines().count().to_string(),
            _ => return Err("Use upper, lower, trim, chars or lines".into()),
        };
        if output.len() + start.len() + expanded.len() > 4096 {
            return Err("Card result too long".into());
        }
        output.push_str(start);
        output.push_str(&expanded);
        rest = end;
    }
    if output.len() + rest.len() > 4096 {
        return Err("Card result too long".into());
    }
    output.push_str(rest);
    Ok(output)
}

pub(super) fn run(store: &Store, request: &str) -> Result<String> {
    let (name, args) = split(request);
    let mut pkg = current(store, name)?.ok_or("Unknown installed app or plugin")?;
    if args.len() > 4096 {
        return Err("Arguments exceed 4 KiB".into());
    }
    let values = if pkg.parameters.is_empty() {
        BTreeMap::from([("input".into(), args.to_owned())])
    } else {
        let values: BTreeMap<String, String> = serde_json::from_str(args).map_err(error)?;
        if values.len() != pkg.parameters.len()
            || pkg.parameters.iter().any(|p| !values.contains_key(p))
            || values.values().any(|v| v.contains('\0'))
        {
            return Err(format!(
                "Expected string parameters: {}",
                pkg.parameters.join(", ")
            ));
        }
        values
    };
    for c in &mut pkg.choices {
        c.result = render(&c.result, &pkg.parameters, &values)?;
    }
    let data = serde_json::json!({"title":pkg.title,"choices":pkg.choices});
    Ok(format!("ATD-CARD/1\n{data}"))
}

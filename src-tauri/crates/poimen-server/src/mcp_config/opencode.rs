//! opencode's form of the entry: `mcp.servers.<name>` of its global configuration file, with
//! `type: "local"` and the command and its arguments in one array. The file is JSON or JSONC, so it
//! is edited as a syntax tree, and an edit that would lose a comment is refused. The functions
//! here take the text and give the new text or the state; the files are the business of the parent.

use std::path::{Path, PathBuf};

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstObject, CstRootNode};
use poimen_protocol::Channel;

use super::{is_console, server_name};

/// The file to read and write, for `json` = `<dir>/opencode.json`: `opencode.jsonc` beside it when
/// only that one exists, else `json`. Both is an error: the documentation of opencode does not say
/// which of the two it prefers.
pub(super) fn config_file(json: PathBuf) -> Result<PathBuf, String> {
    let jsonc = json.with_extension("jsonc");
    // A dangling link counts: it is the user's file.
    let there = |p: &Path| p.symlink_metadata().is_ok();
    match (there(&json), there(&jsonc)) {
        (true, true) => Err(format!(
            "{} and {} both exist; neither is written, keep one of them",
            json.display(),
            jsonc.display()
        )),
        (false, true) => Ok(jsonc),
        _ => Ok(json),
    }
}

/// Comments and trailing commas, and nothing else that is not JSON.
fn parse(text: &str) -> Result<CstRootNode, String> {
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    };
    CstRootNode::parse(text, &options).map_err(|e| format!("cannot be parsed ({e})"))
}

/// The object under `key` of `parent`; `None` when there is no such key.
fn child(parent: &CstObject, key: &str) -> Result<Option<CstObject>, String> {
    let mut found = parent
        .properties()
        .into_iter()
        .filter(|p| p.name().and_then(|n| n.decoded_value().ok()).as_deref() == Some(key));
    let Some(prop) = found.next() else {
        return Ok(None);
    };
    // opencode takes the last one, an edit here the first.
    if found.next().is_some() {
        return Err(format!("\"{key}\" is there twice"));
    }
    match prop.object_value() {
        Some(object) => Ok(Some(object)),
        None => Err(format!("\"{key}\" is not an object")),
    }
}

/// The top object; `None` for a file without a value.
fn top(root: &CstRootNode) -> Result<Option<CstObject>, String> {
    match root.value() {
        None => Ok(None),
        Some(value) => value
            .as_object()
            .map(Some)
            .ok_or_else(|| "the top level is not an object".to_owned()),
    }
}

/// Refuses a file that holds a server directly under `mcp`.
fn refuse_older_shape(mcp: &CstObject) -> Result<(), String> {
    let older = mcp.properties().into_iter().any(|p| {
        let name = p.name().and_then(|n| n.decoded_value().ok());
        name.as_deref() != Some("servers")
            && p.object_value().is_some_and(|o| o.get("type").is_some())
    });
    if older {
        return Err(
            "this configuration uses the older shape of opencode (servers directly under \
             \"mcp\", not under \"mcp.servers\")"
                .to_owned(),
        );
    }
    Ok(())
}

/// The command of `entry` when it is poimen's: a local server that runs `<console> mcp`.
fn our_command(entry: &CstObject, channel: Channel) -> Option<String> {
    let value = |key: &str| entry.get(key)?.value()?.to_serde_value();
    if value("type").is_some_and(|t| t != "local") {
        return None;
    }
    match value("command")?.as_array()?.as_slice() {
        [exe, arg] if arg == "mcp" => exe
            .as_str()
            .filter(|c| is_console(c, channel))
            .map(str::to_owned),
        _ => None,
    }
}

fn comments(node: CstNode, out: &mut Vec<String>) {
    match node.as_comment() {
        Some(comment) => out.push(comment.raw_value()),
        None => node.children().into_iter().for_each(|c| comments(c, out)),
    }
}

/// The text of the edited tree, unless a comment of `text` is not in it anymore.
fn keeping_comments(text: &str, root: &CstRootNode) -> Result<String, String> {
    let new = root.to_string();
    let of = |root: CstRootNode| {
        let mut out = Vec::new();
        root.children()
            .into_iter()
            .for_each(|c| comments(c, &mut out));
        out
    };
    let mut left = of(parse(&new)?);
    for comment in of(parse(text)?) {
        let Some(at) = left.iter().position(|c| *c == comment) else {
            return Err(format!("the change would lose the comment `{comment}`"));
        };
        left.swap_remove(at);
    }
    Ok(new)
}

fn command_value(exe: &str) -> CstInputValue {
    CstInputValue::Array(vec![exe.into(), "mcp".into()])
}

/// `text` with our entry. One of ours only gets the `command` and `type` it lacks, so that what the
/// user added to it stays; a complete one gives `text` as it is.
pub(super) fn install(text: &str, exe: &Path, channel: Channel) -> Result<String, String> {
    let root = parse(text)?;
    let name = server_name(channel);
    let exe = exe.display().to_string();
    let top = match top(&root)? {
        Some(object) => object,
        None => root.object_value_or_set(),
    };
    let mcp = child(&top, "mcp")?;
    if let Some(mcp) = &mcp {
        refuse_older_shape(mcp)?;
    }
    let mcp = mcp.unwrap_or_else(|| top.object_value_or_set("mcp"));
    let servers = child(&mcp, "servers")?.unwrap_or_else(|| mcp.object_value_or_set("servers"));
    if servers.get(&name).is_none() {
        let entry = vec![
            ("type".to_owned(), "local".into()),
            ("command".to_owned(), command_value(&exe)),
        ];
        servers.append(&name, CstInputValue::Object(entry));
        return keeping_comments(text, &root);
    }
    let foreign = || format!("mcp.servers.{name} is not poimen's");
    let entry = child(&servers, &name)
        .map_err(|_| foreign())?
        .ok_or_else(foreign)?;
    let command = our_command(&entry, channel).ok_or_else(foreign)?;
    let typed = entry.get("type").is_some();
    if command == exe && typed {
        return Ok(text.to_owned());
    }
    if !typed {
        entry.insert(0, "type", "local".into());
    }
    if command != exe
        && let Some(prop) = entry.get("command")
    {
        prop.set_value(command_value(&exe));
    }
    keeping_comments(text, &root)
}

/// Our entry, and the objects around it.
fn entry(
    root: &CstRootNode,
    channel: Channel,
) -> Result<Option<(CstObject, CstObject, CstObject)>, String> {
    let Some(top) = top(root)? else {
        return Ok(None);
    };
    let Some(mcp) = child(&top, "mcp")? else {
        return Ok(None);
    };
    let Some(servers) = child(&mcp, "servers")? else {
        return Ok(None);
    };
    let ours = servers
        .get(&server_name(channel))
        .and_then(|p| p.object_value())
        .is_some_and(|e| our_command(&e, channel).is_some());
    Ok(ours.then_some((top, mcp, servers)))
}

/// Whether `object` has no property and no comment.
fn is_empty(object: &CstObject) -> bool {
    object.properties().is_empty() && !object.children().iter().any(CstNode::is_comment)
}

/// `text` without our entry (and without `servers` and `mcp` when that leaves them empty); `None`
/// when there is none.
pub(super) fn uninstall(text: &str, channel: Channel) -> Result<Option<String>, String> {
    let root = parse(text)?;
    let Some((top, mcp, servers)) = entry(&root, channel)? else {
        return Ok(None);
    };
    refuse_older_shape(&mcp)?;
    if let Some(prop) = servers.get(&server_name(channel)) {
        prop.remove();
    }
    for (parent, key, object) in [(&mcp, "servers", servers), (&top, "mcp", mcp.clone())] {
        if is_empty(&object)
            && let Some(prop) = parent.get(key)
        {
            prop.remove();
        }
    }
    keeping_comments(text, &root).map(Some)
}

/// The command of our entry.
pub(super) fn command(text: &str, channel: Channel) -> Result<Option<String>, String> {
    let root = parse(text)?;
    Ok(entry(&root, channel)?.and_then(|(_, _, servers)| {
        let entry = servers.get(&server_name(channel))?.object_value()?;
        our_command(&entry, channel)
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const EXE: &str = "/opt/poimen";

    fn installed(text: &str) -> String {
        install(text, Path::new(EXE), Channel::Stable).unwrap()
    }

    fn value(text: &str) -> Value {
        parse(text).unwrap().to_serde_value().unwrap()
    }

    fn ours() -> Value {
        json!({"type": "local", "command": [EXE, "mcp"]})
    }

    #[test]
    fn a_text_without_a_value_gets_the_entry() {
        for text in ["", "{}", "{\"mcp\": {}}", "{\"mcp\": {\"servers\": {}}}"] {
            let new = installed(text);
            assert_eq!(
                value(&new),
                json!({"mcp": {"servers": {"poimen": ours()}}}),
                "{text}"
            );
            assert_eq!(command(&new, Channel::Stable), Ok(Some(EXE.to_owned())));
        }
    }

    #[test]
    fn other_servers_and_keys_stay_and_a_second_install_changes_nothing() {
        let text = r#"{
  "model": "a/b",
  "mcp": {
    "timeout": 5,
    "servers": {
      "other": {"type": "remote", "url": "https://example.com"}
    }
  }
}
"#;
        let new = installed(text);
        let mut expected = value(text);
        expected["mcp"]["servers"]["poimen"] = ours();
        assert_eq!(value(&new), expected);
        assert_eq!(installed(&new), new);
        let removed = uninstall(&new, Channel::Stable).unwrap().unwrap();
        assert_eq!(removed, text);
        assert_eq!(uninstall(text, Channel::Stable), Ok(None));
    }

    #[test]
    fn comments_and_trailing_commas_stay() {
        let text = r#"// mine
{
  "model": "a/b", // the model
  /* servers */
  "mcp": {
    "servers": {
      "other": {"type": "local", "command": ["x"]}, // keep
    },
  },
}
// the end
"#;
        let new = installed(text);
        for line in text.lines() {
            assert!(new.lines().any(|l| l == line), "{line}: {new}");
        }
        assert_eq!(value(&new)["mcp"]["servers"]["poimen"], ours());
        let removed = uninstall(&new, Channel::Stable).unwrap().unwrap();
        for line in text.lines() {
            assert!(removed.lines().any(|l| l == line), "{line}: {removed}");
        }
        assert_eq!(value(&removed), value(text));
    }

    #[test]
    fn a_comment_inside_our_entry_is_not_lost() {
        let text = r#"{"mcp": {"servers": {"poimen": {
  // why
  "type": "local", "command": ["/opt/poimen", "mcp"]}}}}"#;
        let error = uninstall(text, Channel::Stable).unwrap_err();
        assert!(error.contains("would lose the comment"), "{error}");
    }

    #[test]
    fn an_entry_of_a_moved_binary_keeps_what_the_user_added() {
        let text = r#"{"mcp": {"servers": {"poimen": {
  "command": ["/old/poimen", "mcp"],
  "disabled": true // for now
}}}}"#;
        let new = installed(text);
        assert_eq!(
            value(&new)["mcp"]["servers"]["poimen"],
            json!({"type": "local", "command": [EXE, "mcp"], "disabled": true})
        );
        assert!(new.contains("// for now"), "{new}");
    }

    #[test]
    fn the_older_shape_is_not_written() {
        let text = r#"{"mcp": {"other": {"type": "local", "command": ["x"]}}}"#;
        let error = install(text, Path::new(EXE), Channel::Stable).unwrap_err();
        assert!(error.contains("older shape"), "{error}");
        assert_eq!(uninstall(text, Channel::Stable), Ok(None));
        let both = r#"{"mcp": {"other": {"type": "remote"},
            "servers": {"poimen": {"type": "local", "command": ["/opt/poimen", "mcp"]}}}}"#;
        let error = uninstall(both, Channel::Stable).unwrap_err();
        assert!(error.contains("older shape"), "{error}");
    }

    #[test]
    fn an_entry_of_the_users_with_our_name_is_never_touched() {
        for entry in [
            r#"{"type": "local", "command": ["/opt/mine", "mcp"]}"#,
            r#"{"type": "local", "command": ["/opt/poimen", "serve"]}"#,
            r#"{"type": "local", "command": ["/opt/poimen", "mcp", "-v"]}"#,
            r#"{"type": "remote", "command": ["/opt/poimen", "mcp"]}"#,
            "3",
        ] {
            let text = format!(r#"{{"mcp": {{"servers": {{"poimen": {entry}}}}}}}"#);
            let error = install(&text, Path::new(EXE), Channel::Stable).unwrap_err();
            assert!(error.contains("not poimen's"), "{text}: {error}");
            assert_eq!(uninstall(&text, Channel::Stable), Ok(None), "{text}");
            assert_eq!(command(&text, Channel::Stable), Ok(None), "{text}");
        }
    }

    #[test]
    fn a_text_that_cannot_be_edited_safely_is_refused() {
        for text in [
            "{\"a\": ",
            "{a: 1}",
            "{\"a\": 1 \"b\": 2}",
            "[1]",
            "{\"mcp\": 3}",
            "{\"mcp\": {\"servers\": []}}",
            "{\"mcp\": {}, \"mcp\": {}}",
        ] {
            assert!(
                install(text, Path::new(EXE), Channel::Stable).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn the_rc_entry_leaves_the_stable_one_alone() {
        let stable = installed("{}");
        let rc = Path::new("/opt/poimen-cli-rc");
        let both = install(&stable, rc, Channel::Rc).unwrap();
        assert_eq!(
            value(&both)["mcp"]["servers"]["poimen-rc"]["command"],
            json!(["/opt/poimen-cli-rc", "mcp"])
        );
        let removed = uninstall(&both, Channel::Rc).unwrap().unwrap();
        assert_eq!(value(&removed), value(&stable));
    }

    #[test]
    fn the_file_is_the_one_that_exists() {
        let dir = crate::test_dir::TestDir::new("opencode-file");
        let json = dir.join("opencode.json");
        let jsonc = dir.join("opencode.jsonc");
        assert_eq!(config_file(json.clone()), Ok(json.clone()));
        std::fs::write(&jsonc, "{}").unwrap();
        assert_eq!(config_file(json.clone()), Ok(jsonc.clone()));
        std::fs::write(&json, "{}").unwrap();
        let error = config_file(json.clone()).unwrap_err();
        for file in [&json, &jsonc] {
            assert!(error.contains(&file.display().to_string()), "{error}");
        }
        std::fs::remove_file(&jsonc).unwrap();
        assert_eq!(config_file(json.clone()), Ok(json));
    }
}

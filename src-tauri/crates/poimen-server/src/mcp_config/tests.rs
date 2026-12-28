use super::*;

/// A test directory, removed when the test ends (also when it panics).
struct Dir(crate::test_dir::TestDir);
impl Dir {
    fn new(tag: &str) -> Self {
        Dir(crate::test_dir::TestDir::new(&format!("mcpcfg-{tag}")))
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

fn console(dir: &Dir, channel: Channel) -> PathBuf {
    let p = dir.file(&format!(
        "{}{}",
        console_name(channel),
        std::env::consts::EXE_SUFFIX
    ));
    std::fs::write(&p, "").unwrap();
    p
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn install_adds_the_entry_and_keeps_the_rest_of_the_file() {
    let dir = Dir::new("keep");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("claude.json");
    std::fs::write(
        &path,
        r#"{"numStartups": 7, "mcpServers": {"other": {"command": "x", "args": ["y"]}}}"#,
    )
    .unwrap();
    install(&path, CLAUDE, &exe, Channel::Stable).unwrap();
    let v = read(&path);
    assert_eq!(v["numStartups"], 7);
    assert_eq!(v["mcpServers"]["other"]["command"], "x");
    assert_eq!(v["mcpServers"]["poimen"]["args"], json!(["mcp"]));
    assert_eq!(
        v["mcpServers"]["poimen"]["command"],
        exe.display().to_string()
    );
    assert_eq!(
        status(&path, CLAUDE, Channel::Stable),
        Ok(McpState::Installed)
    );
    // Idempotent.
    install(&path, CLAUDE, &exe, Channel::Stable).unwrap();
    assert_eq!(read(&path)["mcpServers"].as_object().unwrap().len(), 2);
}

#[test]
fn copilot_spells_a_local_server_with_all_tools() {
    let dir = Dir::new("copilot");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("mcp-config.json");
    install(&path, COPILOT, &exe, Channel::Stable).unwrap();
    let v = read(&path);
    assert_eq!(v["mcpServers"]["poimen"]["type"], "local");
    assert_eq!(v["mcpServers"]["poimen"]["tools"], json!(["*"]));
}

#[test]
fn gemini_registers_a_stdio_server_without_trust_in_a_missing_or_empty_file() {
    let dir = Dir::new("gemini-new");
    let exe = console(&dir, Channel::Stable);
    let expected = json!({"mcpServers": {"poimen": {
        "command": exe.display().to_string(), "args": ["mcp"]
    }}});
    for (name, text) in [("missing.json", None), ("empty.json", Some(""))] {
        let path = dir.file(name);
        if let Some(text) = text {
            std::fs::write(&path, text).unwrap();
        }
        install(&path, GEMINI, &exe, Channel::Stable).unwrap();
        assert_eq!(read(&path), expected, "{name}");
    }
}

#[test]
fn gemini_entry_and_hooks_share_a_file_and_leave_the_rest_alone() {
    let dir = Dir::new("gemini-shared");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("settings.json");
    let users = json!({
        "theme": "dark",
        "hooks": {"AfterTool": [{"hooks": [{"type": "command", "command": "mine"}]}]},
        "mcpServers": {"other": {"command": "x", "args": ["y"]}}
    });
    std::fs::write(&path, users.to_string()).unwrap();
    let both = || {
        crate::gemini::install(&path, &exe, Channel::Stable, None).unwrap();
        install(&path, GEMINI, &exe, Channel::Stable).unwrap();
    };
    both();
    let first = std::fs::read_to_string(&path).unwrap();
    let v = read(&path);
    assert_eq!(v["theme"], "dark");
    assert_eq!(v["mcpServers"]["other"], users["mcpServers"]["other"]);
    assert_eq!(v["mcpServers"]["poimen"]["args"], json!(["mcp"]));
    assert_eq!(v["hooks"]["AfterTool"][0], users["hooks"]["AfterTool"][0]);
    assert_eq!(v["hooks"]["AfterTool"].as_array().unwrap().len(), 2);
    both();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
    assert!(crate::gemini::uninstall(&path, Channel::Stable).unwrap());
    assert!(uninstall(&path, CLAUDE, Channel::Stable).unwrap());
    assert_eq!(read(&path), users);
}

#[test]
fn a_gemini_settings_file_with_comments_is_not_rewritten() {
    let dir = Dir::new("gemini-comments");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("settings.json");
    let text = "{\n  // mine\n  \"theme\": \"dark\"\n}\n";
    std::fs::write(&path, text).unwrap();
    let error = install(&path, GEMINI, &exe, Channel::Stable).unwrap_err();
    assert!(error.contains("left untouched"), "{error}");
    assert!(crate::gemini::install(&path, &exe, Channel::Stable, None).is_err());
    assert!(uninstall(&path, CLAUDE, Channel::Stable).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn channels_coexist_and_each_manages_only_its_own() {
    let dir = Dir::new("channels");
    let stable = console(&dir, Channel::Stable);
    let rc = console(&dir, Channel::Rc);
    let path = dir.file("claude.json");
    install(&path, CLAUDE, &stable, Channel::Stable).unwrap();
    install(&path, CLAUDE, &rc, Channel::Rc).unwrap();
    assert_eq!(
        read(&path)["mcpServers"]["poimen-rc"]["args"],
        json!(["mcp"])
    );
    assert!(uninstall(&path, CLAUDE, Channel::Rc).unwrap());
    let v = read(&path);
    assert!(v["mcpServers"].get("poimen-rc").is_none());
    assert!(v["mcpServers"].get("poimen").is_some());
    assert_eq!(status(&path, CLAUDE, Channel::Rc), Ok(McpState::Missing));
    assert_eq!(
        status(&path, CLAUDE, Channel::Stable),
        Ok(McpState::Installed)
    );
    assert!(uninstall(&path, CLAUDE, Channel::Stable).unwrap());
    assert!(read(&path).get("mcpServers").is_none());
}

#[test]
fn an_entry_of_the_users_with_our_name_is_never_touched() {
    let dir = Dir::new("foreign");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("claude.json");
    let text = r#"{"mcpServers": {"poimen": {"command": "/opt/mine", "args": ["serve"]}}}"#;
    std::fs::write(&path, text).unwrap();
    assert!(install(&path, CLAUDE, &exe, Channel::Stable).is_err());
    assert!(!uninstall(&path, CLAUDE, Channel::Stable).unwrap());
    assert_eq!(
        status(&path, CLAUDE, Channel::Stable),
        Ok(McpState::Missing)
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_missing_file_stays_missing_and_garbage_is_left_alone() {
    let dir = Dir::new("edge");
    let path = dir.file("none.json");
    assert!(!uninstall(&path, CLAUDE, Channel::Stable).unwrap());
    assert!(!path.exists());
    assert_eq!(
        status(&path, CLAUDE, Channel::Stable),
        Ok(McpState::Missing)
    );
    let bad = dir.file("bad.json");
    std::fs::write(&bad, "[1]").unwrap();
    assert!(install(&bad, CLAUDE, &dir.file("poimen"), Channel::Stable).is_err());
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[1]");
    let odd = dir.file("odd.json");
    std::fs::write(&odd, r#"{"mcpServers": 3}"#).unwrap();
    assert!(install(&odd, CLAUDE, &dir.file("poimen"), Channel::Stable).is_err());
}

#[test]
fn an_entry_whose_binary_is_gone_is_not_installed() {
    let dir = Dir::new("gone");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("claude.json");
    install(&path, CLAUDE, &exe, Channel::Stable).unwrap();
    std::fs::remove_file(&exe).unwrap();
    assert_eq!(
        status(&path, CLAUDE, Channel::Stable),
        Ok(McpState::Missing)
    );
}

#[test]
fn the_console_binary_is_found_beside_the_server_else_on_path() {
    let dir = Dir::new("find");
    let server = dir.file("poimen-server");
    assert_eq!(console_exe(&server, Channel::Stable, None), None);
    let other = Dir::new("find-path");
    let on_path = console(&other, Channel::Stable);
    let var = std::env::join_paths([&*other.0]).unwrap();
    assert_eq!(
        console_exe(&server, Channel::Stable, Some(&var)),
        Some(on_path)
    );
    let beside = console(&dir, Channel::Stable);
    assert_eq!(
        console_exe(&server, Channel::Stable, Some(&var)),
        Some(beside)
    );
    assert_eq!(console_exe(&server, Channel::Rc, None), None);
}

/// A config of a user's own: comments, a `notify` program, other servers and tables.
const CODEX_USERS: &str = r#"# mine
model = "o3" # the model
notify = ["/usr/bin/poimen-server", "hook", "codex", "poimen-agent-hook"]

[mcp_servers.other]
command = "x" # keep
args = ["y"]

[profiles.fast]
model = "o4-mini"
# the end
"#;

#[test]
fn codex_gets_a_table_in_a_missing_or_empty_file() {
    let dir = Dir::new("codex-new");
    let exe = console(&dir, Channel::Stable);
    for (name, text) in [("missing", None), ("empty", Some(""))] {
        let path = dir.0.join(name).join("config.toml");
        if let Some(text) = text {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        install(&path, CODEX, &exe, Channel::Stable).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let doc: DocumentMut = text.parse().unwrap();
        assert!(text.contains("[mcp_servers.poimen]"), "{name}: {text}");
        assert!(!text.contains("[mcp_servers]"), "{name}: {text}");
        let entry = &doc["mcp_servers"]["poimen"];
        assert_eq!(entry["command"].as_str(), exe.to_str(), "{name}");
        let args = entry["args"].as_array().unwrap().iter();
        assert_eq!(args.map(|a| a.as_str()).collect::<Vec<_>>(), [Some("mcp")]);
        assert_eq!(
            status(&path, CODEX, Channel::Stable),
            Ok(McpState::Installed)
        );
    }
}

#[test]
fn codex_keeps_the_rest_of_the_file_and_uninstall_gives_it_back() {
    let exe = Path::new("/opt/poimen");
    let installed = toml_install(CODEX_USERS, exe, Channel::Stable).unwrap();
    for line in CODEX_USERS.lines() {
        assert!(installed.lines().any(|l| l == line), "{line}: {installed}");
    }
    assert!(installed.contains("[mcp_servers.poimen]\ncommand = \"/opt/poimen\""));
    // A second install changes nothing.
    assert_eq!(
        toml_install(&installed, exe, Channel::Stable).unwrap(),
        installed
    );
    assert_eq!(
        toml_uninstall(&installed, Channel::Stable).unwrap(),
        Some(CODEX_USERS.to_owned())
    );
    assert_eq!(toml_uninstall(CODEX_USERS, Channel::Stable), Ok(None));
}

#[test]
fn codex_entry_of_a_moved_binary_keeps_what_the_user_added() {
    let text = r#"[mcp_servers.poimen]
command = "/old/poimen" # here
args = ["mcp"]
env_vars = ["POIMEN_SOCKET", "POIMEN_TERMINAL_ID", "POIMEN_STATE_DIR"]
tool_timeout_sec = 600

[mcp_servers.poimen.tools.report_done]
approval_mode = "approve"
"#;
    let new = toml_install(text, Path::new("/new/poimen"), Channel::Stable).unwrap();
    assert_eq!(new, text.replace("/old/poimen", "/new/poimen"));
    assert_eq!(
        toml_uninstall(&new, Channel::Stable),
        Ok(Some(String::new()))
    );
}

#[test]
fn codex_entry_made_by_hand_gets_the_variables_it_lacks() {
    let exe = Path::new("/opt/poimen");
    let hand = "[mcp_servers.poimen]\ncommand = \"/opt/poimen\"\nargs = [\"mcp\"]\n";
    for (text, names) in [
        (hand.to_owned(), &CODEX_ENV_VARS[..]),
        (
            format!("{hand}env_vars = [\"MINE\", {{ name = \"POIMEN_SOCKET\" }}]\n"),
            &CODEX_ENV_VARS[1..],
        ),
    ] {
        let new = toml_install(&text, exe, Channel::Stable).unwrap();
        let doc: DocumentMut = new.parse().unwrap();
        let vars = doc["mcp_servers"]["poimen"]["env_vars"].as_array().unwrap();
        let added: Vec<_> = vars.iter().filter_map(|v| v.as_str()).collect();
        assert!(added.ends_with(names), "{new}");
        assert_eq!(new.matches("POIMEN_SOCKET").count(), 1, "{new}");
        assert_eq!(toml_install(&new, exe, Channel::Stable).unwrap(), new);
    }
}

#[test]
fn codex_uninstall_keeps_a_comment_above_the_table() {
    let text =
        "a = 1\n\n# next: try o4\n[mcp_servers.poimen]\ncommand = \"poimen\"\nargs = [\"mcp\"]\n";
    let new = toml_uninstall(text, Channel::Stable).unwrap().unwrap();
    assert!(new.starts_with("a = 1\n"), "{new}");
    assert!(new.contains("# next: try o4"), "{new}");
    assert!(!new.contains("poimen"), "{new}");
}

#[test]
fn codex_leaves_a_table_of_the_users_with_our_name() {
    let dir = Dir::new("codex-foreign");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("config.toml");
    for text in [
        "[mcp_servers.poimen]\ncommand = \"/opt/mine\"\nargs = [\"mcp\"]\n",
        "[mcp_servers.poimen]\ncommand = \"/opt/poimen\"\nargs = [\"serve\"]\n",
        "[mcp_servers.poimen]\nurl = \"https://example.com/mcp\"\n",
        "mcp_servers = 3\n",
        "mcp_servers = { other = { command = \"x\" } }\n",
    ] {
        std::fs::write(&path, text).unwrap();
        let error = install(&path, CODEX, &exe, Channel::Stable).unwrap_err();
        assert!(error.contains("left untouched"), "{error}");
        assert_eq!(
            uninstall(&path, CODEX, Channel::Stable),
            Ok(false),
            "{text}"
        );
        assert_eq!(status(&path, CODEX, Channel::Stable), Ok(McpState::Missing));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn codex_config_that_cannot_be_parsed_is_refused() {
    let dir = Dir::new("codex-bad");
    let exe = console(&dir, Channel::Stable);
    let path = dir.file("config.toml");
    let text = "model = \n[oops\n";
    std::fs::write(&path, text).unwrap();
    for error in [
        install(&path, CODEX, &exe, Channel::Stable).unwrap_err(),
        uninstall(&path, CODEX, Channel::Stable).unwrap_err(),
        status(&path, CODEX, Channel::Stable).unwrap_err(),
    ] {
        assert!(error.contains("not valid TOML"), "{error}");
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn codex_adds_its_table_beside_dotted_keys() {
    let text = "mcp_servers.other.command = \"x\"\n";
    let new = toml_install(text, Path::new("/opt/poimen"), Channel::Stable).unwrap();
    let doc: DocumentMut = new.parse().unwrap();
    assert_eq!(doc["mcp_servers"]["other"]["command"].as_str(), Some("x"));
    assert_eq!(
        toml_command(&new, Channel::Stable),
        Ok(Some("/opt/poimen".to_owned()))
    );
    let removed = toml_uninstall(&new, Channel::Stable).unwrap().unwrap();
    assert_eq!(removed, text);
}

#[test]
fn codex_rc_table_leaves_the_stable_one_alone() {
    let stable = toml_install("", Path::new("/opt/poimen"), Channel::Stable).unwrap();
    let both = toml_install(&stable, Path::new("/opt/poimen-cli-rc"), Channel::Rc).unwrap();
    assert!(both.contains("[mcp_servers.poimen-rc]"), "{both}");
    assert!(both.contains(stable.trim()), "{both}");
    assert_eq!(toml_uninstall(&both, Channel::Rc), Ok(Some(stable)));
}

#[test]
fn opencode_creates_opencode_json_and_an_unparseable_file_is_only_no_entry() {
    let dir = Dir::new("opencode-new");
    let exe = console(&dir, Channel::Stable);
    let path = OPENCODE.file(&dir.0).unwrap();
    assert_eq!(path, dir.0.join(".config/opencode/opencode.json"));
    install(&path, OPENCODE, &exe, Channel::Stable).unwrap();
    assert_eq!(read(&path)["mcp"]["servers"]["poimen"]["type"], "local");
    assert_eq!(
        status(&path, OPENCODE, Channel::Stable),
        Ok(McpState::Installed)
    );
    let text = "{\"mcp\": ";
    std::fs::write(&path, text).unwrap();
    let error = install(&path, OPENCODE, &exe, Channel::Stable).unwrap_err();
    assert!(error.contains("cannot be parsed"), "{error}");
    assert!(uninstall(&path, OPENCODE, Channel::Stable).is_err());
    assert_eq!(
        status(&path, OPENCODE, Channel::Stable),
        Ok(McpState::Missing)
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

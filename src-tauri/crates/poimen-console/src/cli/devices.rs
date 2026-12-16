//! Arguments of `poimen devices`: the paired phones of the local server (ADR 0037).

use super::{Command, exactly, no_more, switch};

#[derive(Debug, PartialEq, Eq)]
pub enum DevicesCommand {
    /// `relay` overrides `relay.url` of config.json.
    Pair {
        relay: Option<String>,
    },
    List {
        json: bool,
    },
    /// `device` is an id or a name.
    Revoke {
        device: String,
    },
    Approvals {
        device: String,
        allow: bool,
    },
}

pub(super) fn parse(args: &[String]) -> Result<Command, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("missing devices command (pair, list, revoke, approvals)".into());
    };
    let command = match sub.as_str() {
        "pair" => DevicesCommand::Pair {
            relay: parse_relay(rest)?,
        },
        "list" => {
            let (json, words) = switch(rest, "--json")?;
            no_more(&words, 0)?;
            DevicesCommand::List { json }
        }
        "revoke" => {
            let [device] = exactly(rest.to_vec(), "device id or name")?;
            DevicesCommand::Revoke { device }
        }
        "approvals" => {
            let [device, state] = exactly(rest.to_vec(), "device id or name, then on or off")?;
            let allow = match state.as_str() {
                "on" => true,
                "off" => false,
                other => return Err(format!("approvals is on or off, got `{other}`")),
            };
            DevicesCommand::Approvals { device, allow }
        }
        other => return Err(format!("unknown devices command `{other}`")),
    };
    Ok(Command::Devices(command))
}

fn parse_relay(args: &[String]) -> Result<Option<String>, String> {
    let mut relay = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--relay" => {
                let url = it.next().filter(|u| !u.is_empty() && !u.starts_with('-'));
                relay = Some(url.ok_or("--relay needs a URL")?.clone());
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            word => return Err(format!("unexpected argument `{word}`")),
        }
    }
    Ok(relay)
}

#[cfg(test)]
mod tests {
    use super::super::{parse, parse_invocation};
    use super::*;

    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    fn devices(a: &[&str]) -> Result<Command, String> {
        parse(&args(a))
    }

    #[test]
    fn pair_takes_an_optional_relay() {
        let pair = |relay: Option<&str>| {
            Ok(Command::Devices(DevicesCommand::Pair {
                relay: relay.map(String::from),
            }))
        };
        assert_eq!(devices(&["devices", "pair"]), pair(None));
        assert_eq!(
            devices(&["devices", "pair", "--relay", "wss://r.example"]),
            pair(Some("wss://r.example"))
        );
        assert!(devices(&["devices", "pair", "--relay"]).is_err());
        assert!(devices(&["devices", "pair", "--yes"]).is_err());
        assert!(devices(&["devices", "pair", "phone"]).is_err());
    }

    #[test]
    fn list_takes_json_only() {
        let list = |json| Ok(Command::Devices(DevicesCommand::List { json }));
        assert_eq!(devices(&["devices", "list"]), list(false));
        assert_eq!(devices(&["devices", "list", "--json"]), list(true));
        assert!(devices(&["devices", "list", "phone"]).is_err());
    }

    #[test]
    fn revoke_takes_one_id_or_name() {
        assert_eq!(
            devices(&["devices", "revoke", "Pixel 9"]),
            Ok(Command::Devices(DevicesCommand::Revoke {
                device: "Pixel 9".into()
            }))
        );
        assert!(devices(&["devices", "revoke"]).is_err());
        assert!(devices(&["devices", "revoke", "a", "b"]).is_err());
    }

    #[test]
    fn approvals_takes_a_device_and_on_or_off() {
        let approvals = |allow| {
            Ok(Command::Devices(DevicesCommand::Approvals {
                device: "dev-1".into(),
                allow,
            }))
        };
        assert_eq!(
            devices(&["devices", "approvals", "dev-1", "on"]),
            approvals(true)
        );
        assert_eq!(
            devices(&["devices", "approvals", "dev-1", "off"]),
            approvals(false)
        );
        assert!(devices(&["devices", "approvals", "dev-1"]).is_err());
        assert!(devices(&["devices", "approvals", "dev-1", "yes"]).is_err());
    }

    #[test]
    fn a_missing_or_unknown_subcommand_is_a_usage_error() {
        assert!(devices(&["devices"]).is_err());
        assert!(devices(&["devices", "trust"]).is_err());
        assert_eq!(devices(&["devices", "--help"]), Ok(Command::Help));
    }

    #[test]
    fn every_devices_command_refuses_a_machine() {
        for command in [
            &["pair"][..],
            &["list"],
            &["revoke", "phone"],
            &["approvals", "phone", "on"],
        ] {
            for machine in [&["--machine", "box"][..], &["--machine=box"]] {
                let all = [machine, &["devices"], command].concat();
                let error = parse_invocation(&args(&all)).unwrap_err();
                assert!(error.contains("takes no --machine"), "{error}");
            }
        }
    }
}

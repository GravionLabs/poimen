//! The write notice of `poimen mcp` on the wire.

use poimen_protocol::{AgentWriteNotice, WriteAllowance};
use serde_json::{Value, json};

#[test]
fn a_write_notice_carries_what_allowed_it_and_an_older_one_says_nothing() {
    let mut notice = json!({"caller_terminal_id": "t1", "action": "start_shell",
        "space_id": "s1", "text": "ls", "confirmed": false});
    let parse = |v: &Value| serde_json::from_value::<AgentWriteNotice>(v.clone()).unwrap();
    let older = parse(&notice);
    assert_eq!(older.allowed_by, None);
    assert_eq!(serde_json::to_value(&older).unwrap(), notice);

    notice["allowed_by"] = json!({"by": "grant", "id": "g1"});
    let newer = parse(&notice);
    assert_eq!(
        newer.allowed_by,
        Some(WriteAllowance::Grant { id: "g1".into() })
    );
    assert_eq!(serde_json::to_value(&newer).unwrap(), notice);

    // A reason a later version added is not an error.
    notice["allowed_by"] = json!({"by": "something_new"});
    assert_eq!(parse(&notice).allowed_by, Some(WriteAllowance::Unknown));
}

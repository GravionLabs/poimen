use super::*;

#[test]
fn the_step_token_and_its_older_name_show_the_same_step() {
    // (`step`, `deliver_step`, shown): a line repeats no text, so each layout token is alone.
    for (step, older, shown) in [
        (Some("review"), None, "review"),
        (None, Some("build"), "build"),
        (Some("review"), Some("build"), "review"),
        (Some(" "), Some("build"), "build"),
    ] {
        for token in ["title", "$step", "$deliver_step"] {
            let mut m = model();
            let t2 = m.terminals.iter_mut().find(|t| t.id == "t2").unwrap();
            for (name, value) in [("step", step), ("deliver_step", older)] {
                t2.tokens
                    .extend(value.map(|v| (name.to_owned(), v.to_owned())));
            }
            let one = SidebarRows {
                agent: Some(vec![tokens(&[token])]),
                ..SidebarRows::default()
            };
            let rows = m.rows(&one, SidebarSort::Manual, None);
            assert_eq!(texts(&rows[3]), [shown], "{token} {step:?} {older:?}");
        }
    }
}

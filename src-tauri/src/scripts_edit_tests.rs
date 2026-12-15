use super::*;
use crate::scripts::list_scripts;
use crate::test_dir::TestDir;
use poimen_core::script_trust::{ScriptTrust, trusted_scripts};

const GOOD: &str = "---\ndescription: Does it\n---\nPrompt.\n";
const EDITED: &str = "---\ndescription: Does more\n---\nOther prompt.\n";

struct Fixture {
    dir: TestDir,
    repo: PathBuf,
    user: PathBuf,
    home: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let dir = TestDir::new(&format!("poimen-scripts-edit-{name}-"));
    let repo = dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    Fixture {
        repo,
        user: dir.join("user/scripts"),
        home: dir.join("home"),
        dir,
    }
}

impl Fixture {
    fn places(&self) -> Places {
        Places::new(Some(&self.repo), Some(self.user.clone()))
    }

    fn project(&self, file: &str) -> PathBuf {
        self.repo.join(".agents/scripts").join(file)
    }

    fn put(&self, path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn save(&self, place: Place, file: &str, content: &str, base: Option<&str>) -> Saved {
        save_script(&self.places(), &self.home, place, file, content, base).unwrap()
    }

    fn create(&self, place: Place, name: &str) -> Created {
        create_script(&self.places(), &self.home, place, name).unwrap()
    }

    fn duplicate(&self, place: Place, file: &str) -> Created {
        duplicate_script(&self.places(), &self.home, place, file).unwrap()
    }

    /// What the list says about the trust of a project script.
    fn trust(&self, file: &str) -> Option<ScriptTrust> {
        let list = list_scripts(Some(&self.repo), None, &trusted_scripts(&self.home));
        list.project
            .iter()
            .find(|r| r.file_name == file)
            .and_then(|r| r.trust)
    }

    fn entries(&self) -> usize {
        trusted_scripts(&self.home).values().map(|f| f.len()).sum()
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn created(file: &str, path: &Path) -> Created {
    Created::Created {
        file: file.to_owned(),
        path: text(path),
    }
}

#[test]
fn read_gives_the_text_or_none_for_a_missing_file() {
    let f = fixture("read");
    f.put(&f.project("a.md"), GOOD);
    let got = read_script(&f.places(), Place::Project, "a.md").unwrap();
    assert_eq!(got.text.as_deref(), Some(GOOD));
    assert_eq!(got.path, text(&f.project("a.md")));
    let missing = read_script(&f.places(), Place::User, "a.md").unwrap();
    assert_eq!(missing.text, None);
}

#[test]
fn a_path_outside_both_directories_is_refused_by_every_command() {
    let f = fixture("outside");
    f.put(&f.repo.join("secret.md"), GOOD);
    let outside = text(&f.repo.join("secret.md"));
    for file in [
        "../../secret.md",
        "..",
        "sub/a.md",
        "..\\a.md",
        "./a.md",
        "a.txt",
        "",
        outside.as_str(),
    ] {
        for place in [Place::Project, Place::User] {
            let p = f.places();
            assert!(read_script(&p, place, file).is_err(), "{file}");
            assert!(
                save_script(&p, &f.home, place, file, EDITED, Some(GOOD)).is_err(),
                "{file}"
            );
            assert!(
                duplicate_script(&p, &f.home, place, file).is_err(),
                "{file}"
            );
            assert!(delete_script(&p, &f.home, place, file).is_err(), "{file}");
        }
    }
    assert!(matches!(
        f.create(Place::Project, "../x"),
        Created::Refused { .. }
    ));
    assert_eq!(read(&f.repo.join("secret.md")), GOOD);
}

#[test]
fn a_project_write_needs_a_space_directory() {
    let f = fixture("nospace");
    let places = Places::new(None, Some(f.user.clone()));
    assert!(create_script(&places, &f.home, Place::Project, "a").is_err());
}

#[cfg(unix)]
#[test]
fn links_out_of_the_directory_are_refused() {
    use std::os::unix::fs::symlink;
    let f = fixture("links");
    let secret = f.dir.join("secret.md");
    f.put(&secret, GOOD);
    std::fs::create_dir_all(f.project("")).unwrap();
    symlink(&secret, f.project("a.md")).unwrap();
    let p = f.places();
    assert!(read_script(&p, Place::Project, "a.md").is_err());
    assert!(save_script(&p, &f.home, Place::Project, "a.md", EDITED, Some(GOOD)).is_err());
    assert_eq!(read(&secret), GOOD);

    // The whole directory linked out of the repository.
    std::fs::remove_dir_all(f.repo.join(".agents")).unwrap();
    let elsewhere = f.dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    symlink(&elsewhere, f.repo.join(".agents")).unwrap();
    assert!(create_script(&p, &f.home, Place::Project, "b").is_err());
    assert!(!elsewhere.join("scripts").exists());
}

#[test]
fn save_writes_a_valid_script_and_trusts_the_bytes_of_a_project_script() {
    let f = fixture("save");
    f.put(&f.project("a.md"), GOOD);
    assert_eq!(f.trust("a.md"), Some(ScriptTrust::Untrusted));
    assert_eq!(
        f.save(Place::Project, "a.md", EDITED, Some(GOOD)),
        Saved::Written
    );
    assert_eq!(read(&f.project("a.md")), EDITED);
    assert_eq!(f.trust("a.md"), Some(ScriptTrust::Trusted));
    // A change made outside the app asks again.
    f.put(&f.project("a.md"), GOOD);
    assert_eq!(f.trust("a.md"), Some(ScriptTrust::Changed));
    // No temporary file stays behind.
    let names: Vec<_> = std::fs::read_dir(f.project("")).unwrap().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn a_save_drops_the_schedule_consent_unless_the_content_stays_the_same() {
    let f = fixture("save-consent");
    f.put(&f.project("a.md"), GOOD);
    let root = text(&f.repo);
    let consent = |content: &str| {
        poimen_core::script_trust::trust_script(
            &f.home,
            &root,
            ".agents/scripts/a.md",
            content.as_bytes(),
            true,
        )
        .unwrap();
    };
    let consented = || trusted_scripts(&f.home)[&root][".agents/scripts/a.md"].schedule;
    consent(GOOD);
    // Saving what the file holds changes nothing, the consent stays.
    assert_eq!(
        f.save(Place::Project, "a.md", GOOD, Some(GOOD)),
        Saved::Written
    );
    assert!(consented());
    // A changed script is trusted for manual runs only: its schedule asks again.
    assert_eq!(
        f.save(Place::Project, "a.md", EDITED, Some(GOOD)),
        Saved::Written
    );
    assert_eq!(f.trust("a.md"), Some(ScriptTrust::Trusted));
    assert!(!consented());
}

#[test]
fn save_of_a_user_script_stores_no_trust() {
    let f = fixture("save-user");
    assert_eq!(f.save(Place::User, "a.md", GOOD, None), Saved::Written);
    assert_eq!(read(&f.user.join("a.md")), GOOD);
    assert_eq!(f.entries(), 0);
}

#[test]
fn an_invalid_script_is_not_written_and_not_trusted() {
    let f = fixture("invalid");
    f.put(&f.project("a.md"), GOOD);
    let bad = "---\ntimeout: 3h\n---\n";
    let Saved::Invalid { errors } = f.save(Place::Project, "a.md", bad, Some(GOOD)) else {
        panic!("not refused");
    };
    let keys: Vec<&str> = errors.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, ["timeout", "body"]);
    assert!(errors[0].reason.contains("longer than 2h"));
    assert_eq!(read(&f.project("a.md")), GOOD);
    assert_eq!(f.entries(), 0);
}

#[test]
fn a_name_another_script_of_the_directory_has_is_refused() {
    let f = fixture("duplicate-name");
    f.put(&f.project("a.md"), GOOD);
    let taken = "---\nname: a\n---\nPrompt.\n";
    let Saved::Invalid { errors } = f.save(Place::Project, "b.md", taken, None) else {
        panic!("not refused");
    };
    assert_eq!(errors[0].key, "name");
    assert!(!f.project("b.md").exists());
}

#[test]
fn a_file_changed_or_removed_outside_is_not_overwritten() {
    let f = fixture("conflict");
    f.put(&f.project("a.md"), "outside\n");
    assert_eq!(
        f.save(Place::Project, "a.md", EDITED, Some(GOOD)),
        Saved::Changed {
            disk: Some("outside\n".into())
        }
    );
    assert_eq!(read(&f.project("a.md")), "outside\n");
    // Removed outside: not created again without a choice.
    assert_eq!(
        f.save(Place::Project, "gone.md", EDITED, Some(GOOD)),
        Saved::Changed { disk: None }
    );
    assert!(!f.project("gone.md").exists());
    // "Keep mine" sends what is on disk as the base.
    assert_eq!(
        f.save(Place::Project, "a.md", EDITED, Some("outside\n")),
        Saved::Written
    );
    assert_eq!(read(&f.project("a.md")), EDITED);
}

#[test]
fn create_writes_a_valid_untrusted_script_from_the_template() {
    let f = fixture("create");
    assert_eq!(
        f.create(Place::Project, "review"),
        created("review.md", &f.project("review.md"))
    );
    assert_eq!(
        read(&f.project("review.md")),
        "---\nname: \"review\"\ndescription: What this script does\nharness: claude\ntools: [Read]\noutput: { target: show }\n---\n\nDescribe what the agent should do.\n"
    );
    let list = list_scripts(Some(&f.repo), None, &trusted_scripts(&f.home));
    assert!(list.project[0].errors.is_empty());
    assert_eq!(f.trust("review.md"), Some(ScriptTrust::Untrusted));
    // `.md` is optional, and a name YAML would read as another type works.
    assert_eq!(
        f.create(Place::User, "true.md"),
        created("true.md", &f.user.join("true.md"))
    );
}

#[test]
fn create_refuses_an_existing_file_a_taken_name_and_a_bad_name() {
    let f = fixture("create-refused");
    f.put(&f.project("a.md"), "mine\n");
    f.put(&f.project("other.md"), "---\nname: b\n---\nPrompt.\n");
    assert_eq!(
        f.create(Place::Project, "a"),
        Created::Refused {
            reason: "A file named a.md exists already".into()
        }
    );
    assert_eq!(read(&f.project("a.md")), "mine\n");
    for name in ["b", "My Script", "-a", "", "a\"\ntools: [Bash]"] {
        assert!(
            matches!(f.create(Place::Project, name), Created::Refused { .. }),
            "{name}"
        );
    }
    assert!(!f.project("b.md").exists());
}

#[test]
fn duplicate_numbers_the_copies_renames_them_and_does_not_trust_them() {
    let f = fixture("copy");
    let source = "---\nname: review\ntools: [Read]\n---\nPrompt.\n";
    assert_eq!(f.save(Place::Project, "r.md", source, None), Saved::Written);
    assert_eq!(
        f.duplicate(Place::Project, "r.md"),
        created("review-copy.md", &f.project("review-copy.md"))
    );
    assert_eq!(
        f.duplicate(Place::Project, "r.md"),
        created("review-copy-2.md", &f.project("review-copy-2.md"))
    );
    assert_eq!(
        read(&f.project("review-copy-2.md")),
        "---\nname: \"review-copy-2\"\ntools: [Read]\n---\nPrompt.\n"
    );
    assert_eq!(f.trust("review-copy.md"), Some(ScriptTrust::Untrusted));
    assert_eq!(f.trust("r.md"), Some(ScriptTrust::Trusted));
    let list = list_scripts(Some(&f.repo), None, &trusted_scripts(&f.home));
    assert!(list.project.iter().all(|r| r.errors.is_empty()));
}

#[test]
fn a_copy_is_not_trusted_by_an_old_entry_of_its_path() {
    let f = fixture("copy-stale");
    assert_eq!(
        f.save(Place::Project, "a-copy.md", GOOD, None),
        Saved::Written
    );
    std::fs::remove_file(f.project("a-copy.md")).unwrap();
    f.put(&f.project("a.md"), GOOD);
    f.duplicate(Place::Project, "a.md");
    assert_eq!(f.trust("a-copy.md"), Some(ScriptTrust::Untrusted));
}

#[test]
fn a_copy_keeps_line_endings_and_a_long_name_stays_a_name() {
    assert_eq!(
        renamed(
            "---\r\nname: >\r\n  old\r\nx: 1\r\n---\r\nname: body\r\n",
            "new"
        ),
        "---\r\nname: \"new\"\r\nx: 1\r\n---\r\nname: body\r\n"
    );
    let long = "a".repeat(64);
    assert_eq!(copy_name(&long, 12), format!("{}-copy-12", "a".repeat(56)));
}

#[test]
fn a_script_whose_name_cannot_be_rewritten_is_not_copied() {
    let f = fixture("copy-flow");
    f.put(&f.user.join("a.md"), "---\n{ name: a }\n---\nPrompt.\n");
    assert!(matches!(
        f.duplicate(Place::User, "a.md"),
        Created::Refused { .. }
    ));
    assert!(!f.user.join("a-copy.md").exists());
}

#[test]
fn delete_removes_the_file_and_its_trust_entry_only() {
    let f = fixture("delete");
    f.save(Place::Project, "a.md", GOOD, None);
    f.save(Place::Project, "b.md", EDITED, None);
    assert_eq!(f.entries(), 2);
    delete_script(&f.places(), &f.home, Place::Project, "a.md").unwrap();
    assert!(!f.project("a.md").exists() && f.project("b.md").exists());
    assert_eq!(f.entries(), 1);
    assert_eq!(f.trust("b.md"), Some(ScriptTrust::Trusted));
    // Already gone: nothing to do.
    delete_script(&f.places(), &f.home, Place::Project, "a.md").unwrap();
}

#[test]
fn a_gh_aw_workflow_is_read_but_never_written() {
    let f = fixture("workflows");
    let places = f.places();
    let workflow = f.repo.join(".github/workflows/triage.md");
    f.put(
        &workflow,
        "---\non:\n  workflow_dispatch:\nengine: claude\n---\nHi.\n",
    );
    let read = read_script(&places, Place::Workflows, "triage.md").unwrap();
    assert_eq!(
        read.text.as_deref(),
        Some("---\non:\n  workflow_dispatch:\nengine: claude\n---\nHi.\n")
    );
    let refused = "poimen does not write gh-aw workflows; edit them in the repository";
    let home = f.repo.join("home");
    assert_eq!(
        save_script(&places, &home, Place::Workflows, "triage.md", "x", None).unwrap_err(),
        refused
    );
    assert_eq!(
        create_script(&places, &home, Place::Workflows, "new").unwrap_err(),
        refused
    );
    assert_eq!(
        duplicate_script(&places, &home, Place::Workflows, "triage.md").unwrap_err(),
        refused
    );
    assert_eq!(
        delete_script(&places, &home, Place::Workflows, "triage.md").unwrap_err(),
        refused
    );
    assert!(workflow.is_file());
}

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;

const WSL2_MOUNTS: &str = "\
none /usr/lib/wsl/drivers 9p ro,dirsync,aname=drivers;fmask=222;dmask=222 0 0
/dev/sdc / ext4 rw,relatime 0 0
C:\\134 /mnt/c 9p rw,dirsync,aname=drvfs;path=C:\\;uid=1000;symlinkroot=/mnt/ 0 0
D:\\134 /d 9p rw,aname=drvfs;path=D:\\ 0 0
E: /media/my\\040disk drvfs rw,noatime 0 0
F: /media/my\\040disk/inner drvfs rw 0 0
";

fn reader(files: &[(&str, &str)]) -> impl Fn(&Path) -> Option<String> {
    let files: BTreeMap<PathBuf, String> = files
        .iter()
        .map(|(p, t)| (PathBuf::from(p), (*t).to_owned()))
        .collect();
    move |path| files.get(path).cloned()
}

fn no_var(_: &str) -> Option<String> {
    None
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[test]
fn windows_mounts_are_read_wherever_they_are() {
    let read = reader(&[("/proc/self/mounts", WSL2_MOUNTS)]);
    assert_eq!(
        windows_mounts(&read),
        paths(&["/mnt/c", "/d", "/media/my disk"])
    );
}

#[test]
fn wsl_is_known_by_its_kernel_its_interop_handler_or_its_distribution() {
    let none = reader(&[]);
    assert!(!is_wsl(&none, &no_var));
    assert!(!is_wsl(&none, &|_| Some(String::new())));
    assert!(is_wsl(&none, &|n| (n == "WSL_DISTRO_NAME")
        .then(|| "Ubuntu".into())));
    let kernel = reader(&[(
        "/proc/sys/kernel/osrelease",
        "6.6.87.2-microsoft-standard-WSL2",
    )]);
    assert!(is_wsl(&kernel, &no_var));
    let linux = reader(&[("/proc/sys/kernel/osrelease", "7.0.0-44-generic")]);
    assert!(!is_wsl(&linux, &no_var));
    for name in ["WSLInterop", "WSLInterop-late"] {
        let handler = format!("/proc/sys/fs/binfmt_misc/{name}");
        assert!(is_wsl(&reader(&[(&handler, "enabled")]), &no_var), "{name}");
    }
}

#[test]
fn in_wsl_the_drives_the_runtime_and_the_variable_are_hidden() {
    let read = reader(&[
        ("/proc/sys/kernel/osrelease", "5.15-microsoft-standard-WSL2"),
        ("/proc/self/mounts", WSL2_MOUNTS),
    ]);
    let hidden = hidden(&read, &no_var);
    assert_eq!(
        hidden.paths,
        paths(&["/mnt", "/d", "/media/my disk", "/run/WSL", "/init"])
    );
    assert_eq!(hidden.var, Some("WSL_INTEROP"));
    assert_eq!(hidden.holding(Path::new("/d/src")), Some(Path::new("/d")));
    assert_eq!(hidden.holding(Path::new("/home/u/src")), None);
}

#[test]
fn a_windows_mount_is_hidden_when_nothing_else_says_wsl() {
    let read = reader(&[("/proc/self/mounts", "D: /d drvfs rw 0 0\n")]);
    let hidden = hidden(&read, &no_var);
    assert_eq!(hidden.paths, paths(&["/mnt", "/d", "/run/WSL", "/init"]));
    assert_eq!(hidden.var, Some("WSL_INTEROP"));
}

#[test]
fn outside_wsl_nothing_is_hidden() {
    let read = reader(&[
        ("/proc/sys/kernel/osrelease", "7.0.0-44-generic"),
        (
            "/proc/self/mounts",
            "/dev/sda / ext4 rw 0 0\nshare /srv 9p rw,aname=share 0 0\n",
        ),
    ]);
    assert_eq!(hidden(&read, &no_var), Hidden::default());
}

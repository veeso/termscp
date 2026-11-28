//! # Path
//!
//! Path related utilities

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use typed_path::{TypedPath, TypedPathBuf};

/// Absolutize target path if relative.
/// For example:
///
/// ```rust
/// assert_eq!(absolutize(&Path::new("/home/omar"), &Path::new("readme.txt")).as_path(), Path::new("/home/omar/readme.txt"));
/// assert_eq!(absolutize(&Path::new("/home/omar"), &Path::new("/tmp/readme.txt")).as_path(), Path::new("/tmp/readme.txt"));
/// ```
pub fn absolutize(wrkdir: &Path, target: &Path) -> PathBuf {
    let raw = match target.is_absolute() {
        true => target.to_path_buf(),
        false => {
            let mut p: PathBuf = wrkdir.to_path_buf();
            p.push(target);
            p
        }
    };
    normalize(&raw)
}

/// Interprets remote roots using the same syntax as the protocol backends.
fn remote_path(path: &Path) -> TypedPath<'_> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if !bytes.starts_with(b"/") && remotefs::path::ensure_absolute(path).is_ok() {
        TypedPath::windows(bytes)
    } else {
        TypedPath::unix(bytes)
    }
}

fn into_os_path(path: TypedPathBuf) -> PathBuf {
    // SAFETY: All components come from OsStr::as_encoded_bytes on this platform.
    // Joining and normalizing only remove components or insert ASCII separators.
    unsafe { OsString::from_encoded_bytes_unchecked(path.into_vec()) }.into()
}

/// Absolutizes a remote path and resolves dot components within its root.
pub fn absolutize_remote(wrkdir: &Path, target: &Path) -> PathBuf {
    let joined = join_remote(wrkdir, target);
    into_os_path(remote_path(&joined).normalize())
}

/// Joins remote paths using the base's syntax. An absolute target replaces the base.
pub fn join_remote(base: &Path, name: impl AsRef<Path>) -> PathBuf {
    let name = name.as_ref();
    if remotefs::path::ensure_absolute(name).is_ok() {
        return name.to_path_buf();
    }
    into_os_path(remote_path(base).join(name.as_os_str().as_encoded_bytes()))
}

/// Join `name` to `base`, which lives on a remote filesystem when `remote` is true.
///
/// Remote paths are joined with [`join_remote`], local ones with [`Path::join`].
pub fn join_path(base: &Path, name: impl AsRef<Path>, remote: bool) -> PathBuf {
    if remote {
        join_remote(base, name)
    } else {
        base.join(name)
    }
}

/// Normalize a path by resolving `.` and `..` components lexically
/// (without touching the filesystem).
pub fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<Component> = Vec::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                // Pop the last normal component; never pop past root
                if let Some(Component::Normal(_)) = parts.last() {
                    parts.pop();
                }
            }
            Component::CurDir => {} // skip `.`
            other => parts.push(other),
        }
    }
    parts.iter().collect()
}

/// This function will get the difference from path `path` to `base`. Basically will remove `base` from `path`
///
/// For example:
///
/// ```rust
/// assert_eq!(diff_paths(&Path::new("/foo/bar"), &Path::new("/")).as_path(), Path::new("foo/bar"));
/// assert_eq!(diff_paths(&Path::new("/foo/bar"), &Path::new("/foo")).as_path(), Path::new("bar"));
/// ```
///
/// This function has been written by <https://github.com/Manishearth>
/// and is licensed under the APACHE-2/MIT license <https://github.com/Manishearth/pathdiff>
pub fn diff_paths<P>(path: P, base: P) -> Option<PathBuf>
where
    P: AsRef<Path>,
{
    let path = path.as_ref();
    let base = base.as_ref();

    if path.is_absolute() != base.is_absolute() {
        if path.is_absolute() {
            Some(PathBuf::from(path))
        } else {
            None
        }
    } else {
        let mut ita = path.components();
        let mut itb = base.components();
        let mut comps: Vec<Component> = vec![];
        loop {
            match (ita.next(), itb.next()) {
                (None, None) => break,
                (Some(a), None) => {
                    comps.push(a);
                    comps.extend(ita.by_ref());
                    break;
                }
                (None, _) => comps.push(Component::ParentDir),
                (Some(a), Some(b)) if comps.is_empty() && a == b => (),
                (Some(a), Some(Component::CurDir)) => comps.push(a),
                (Some(_), Some(Component::ParentDir)) => return None,
                (Some(a), Some(_)) => {
                    comps.push(Component::ParentDir);
                    for _ in itb {
                        comps.push(Component::ParentDir);
                    }
                    comps.push(a);
                    comps.extend(ita.by_ref());
                    break;
                }
            }
        }
        Some(comps.iter().map(|c| c.as_os_str()).collect())
    }
}

/// Returns whether `p` is child (direct/indirect) of ancestor `ancestor`
pub fn is_child_of<P: AsRef<Path>>(p: P, ancestor: P) -> bool {
    p.as_ref().ancestors().any(|x| x == ancestor.as_ref())
}

#[cfg(test)]
mod test {

    use super::*;

    #[test]
    fn absolutize_path() {
        assert_eq!(
            absolutize(Path::new("/home/omar"), Path::new("readme.txt")).as_path(),
            Path::new("/home/omar/readme.txt")
        );
        assert_eq!(
            absolutize(Path::new("/home/omar"), Path::new("/tmp/readme.txt")).as_path(),
            Path::new("/tmp/readme.txt")
        );
    }

    #[test]
    fn absolutize_resolves_parent_dir() {
        assert_eq!(
            absolutize(Path::new("/home/omar"), Path::new("..")).as_path(),
            Path::new("/home")
        );
        assert_eq!(
            absolutize(Path::new("/home/omar"), Path::new("../docs")).as_path(),
            Path::new("/home/docs")
        );
        assert_eq!(
            absolutize(Path::new("/home"), Path::new("..")).as_path(),
            Path::new("/")
        );
    }

    #[test]
    fn absolutize_resolves_current_dir() {
        assert_eq!(
            absolutize(Path::new("/home/omar"), Path::new(".")).as_path(),
            Path::new("/home/omar")
        );
        assert_eq!(
            absolutize(Path::new("/home/omar"), Path::new("./docs")).as_path(),
            Path::new("/home/omar/docs")
        );
    }

    #[test]
    fn normalize_path() {
        assert_eq!(normalize(Path::new("/a/b/../c")), Path::new("/a/c"));
        assert_eq!(normalize(Path::new("/a/b/./c")), Path::new("/a/b/c"));
        assert_eq!(normalize(Path::new("/a/b/c/../..")), Path::new("/a"));
        assert_eq!(normalize(Path::new("/")), Path::new("/"));
        // Parent beyond root stays at root
        assert_eq!(normalize(Path::new("/..")), Path::new("/"));
    }

    #[test]
    fn calc_diff_paths() {
        assert_eq!(
            diff_paths(&Path::new("/foo/bar"), &Path::new("/"))
                .unwrap()
                .as_path(),
            Path::new("foo/bar")
        );
        assert_eq!(
            diff_paths(&Path::new("/foo/bar"), &Path::new("/foo"))
                .unwrap()
                .as_path(),
            Path::new("bar")
        );
        assert_eq!(
            diff_paths(&Path::new("/foo/bar/chiedo.gif"), &Path::new("/"))
                .unwrap()
                .as_path(),
            Path::new("foo/bar/chiedo.gif")
        );
    }

    #[test]
    fn join_remote_uses_forward_slash() {
        // compared as strings: `Path` equality ignores the separator on Windows
        let join = |base: &str, name: &str| -> String {
            join_remote(Path::new(base), name)
                .to_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(
            join("/home/user/tmp", "file.txt"),
            "/home/user/tmp/file.txt"
        );
        assert_eq!(
            join("/home/user/tmp/", "file.txt"),
            "/home/user/tmp/file.txt"
        );
        assert_eq!(join("/", "file.txt"), "/file.txt");
        assert_eq!(join("", "file.txt"), "file.txt");
        assert_eq!(join("/home", "dir/file.txt"), "/home/dir/file.txt");
        // like `Path::join`, an absolute name replaces the base
        assert_eq!(join("/home", "/etc/hosts"), "/etc/hosts");
    }

    #[test]
    fn absolutize_remote_uses_forward_slash() {
        // compared as strings: `Path` equality ignores the separator on Windows
        let abs = |wrkdir: &str, target: &str| -> String {
            absolutize_remote(Path::new(wrkdir), Path::new(target))
                .to_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(abs("/home/omar", "readme.txt"), "/home/omar/readme.txt");
        assert_eq!(abs("/home/omar", "/tmp/readme.txt"), "/tmp/readme.txt");
        assert_eq!(abs("/home/omar", "docs/a/b"), "/home/omar/docs/a/b");
        assert_eq!(abs("/home/omar", ".."), "/home");
        assert_eq!(abs("/home/omar", "../docs"), "/home/docs");
        assert_eq!(abs("/home/omar", "./docs/../src"), "/home/omar/src");
        assert_eq!(abs("/home/omar/", "docs"), "/home/omar/docs");
        assert_eq!(abs("/home/omar", "/tmp//a/./b/"), "/tmp/a/b");
        assert_eq!(abs("/", "docs"), "/docs");
        assert_eq!(abs("/home", "../../.."), "/");
        assert_eq!(abs("/home/omar", "."), "/home/omar");
    }

    #[test]
    fn remote_windows_roots() {
        for (root, file) in [
            (r"C:\", r"C:\logs"),
            (r"\\host\share", r"\\host\share\logs"),
        ] {
            assert_eq!(join_remote(Path::new("/cwd"), file).as_os_str(), file);
            assert_eq!(
                absolutize_remote(Path::new("/cwd"), Path::new(file)).as_os_str(),
                file
            );
            assert_eq!(
                absolutize_remote(Path::new(root), Path::new(r"..\..\logs")).as_os_str(),
                file
            );
        }
        assert_eq!(
            absolutize_remote(Path::new("/cwd"), Path::new(r"a\b")).as_os_str(),
            r"/cwd/a\b"
        );
    }

    #[cfg(unix)]
    #[test]
    fn remote_paths_preserve_non_utf8() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let base = Path::new(OsStr::from_bytes(b"/home/\xff"));
        let name = Path::new(OsStr::from_bytes(b"a\xfe"));
        let expected = OsStr::from_bytes(b"/home/\xff/a\xfe");
        assert_eq!(join_remote(base, name).as_os_str(), expected);
        assert_eq!(
            absolutize_remote(base, Path::new(OsStr::from_bytes(b"old/../a\xfe"))).as_os_str(),
            expected
        );
    }

    #[test]
    fn should_tell_whether_path_is_child_of() {
        assert!(is_child_of(
            Path::new("/home/foo/foo.txt"),
            Path::new("/home"),
        ));
        assert!(is_child_of(
            Path::new("/home/foo/foo.txt"),
            Path::new("/home/foo/"),
        ));
        assert!(is_child_of(
            Path::new("/home/foo/foo.txt"),
            Path::new("/home/foo/foo.txt"),
        ));
        assert!(!is_child_of(
            Path::new("/home/foo/foo.txt"),
            Path::new("/tmp"),
        ));
    }
}

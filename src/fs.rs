//! The filesystem which [`reinstall`](crate::reinstall) works in.
//!
//! [`Real`] is used unless another [`Filesystem`] is given. The `Filesystem` of
//! [terrarium] is one too, so an update can be tested in memory or staged: with
//! the `terrarium-core1` feature that of terrarium `0.10` and later, which is
//! in [terrarium-core] `1.0`, and with `terrarium09` that of `0.9`.
//!
//! [terrarium]: https://docs.rs/terrarium
//! [terrarium-core]: https://docs.rs/terrarium-core/1

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

/// What is needed of a filesystem to replace an executable in it.
///
/// # Examples
///
/// ```
/// use std::path::Path;
///
/// use reinstallme::fs::Filesystem;
/// use reinstallme::reinstall::{Error, replace_with};
///
/// fn install(fs: &impl Filesystem) -> Result<(), Error> {
///     replace_with(fs, Path::new("/app/new"), Path::new("/app/trug"))
/// }
/// ```
pub trait Filesystem {
    /// An open file.
    type File: Read + Write + Seek;

    /// The absolute path of `path`, with symbolic links resolved, like
    /// [`std::fs::canonicalize`].
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;

    /// Open a file to read it, like [`File::open`].
    fn open(&self, path: &Path) -> io::Result<Self::File>;

    /// Open a file to write to it, creating it or removing what is in it, like
    /// [`File::create`].
    fn create(&self, path: &Path) -> io::Result<Self::File>;

    /// Create a directory and its parents where missing, like
    /// [`std::fs::create_dir_all`].
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;

    /// Remove a directory and everything in it, like
    /// [`std::fs::remove_dir_all`].
    fn remove_dir_all(&self, path: &Path) -> io::Result<()>;

    /// Remove a file, like [`std::fs::remove_file`].
    fn remove_file(&self, path: &Path) -> io::Result<()>;

    /// Move a file, replacing any file at `to`, like [`std::fs::rename`].
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Let everyone run a file, by giving it the mode `0o755` on Unix. Does
    /// nothing where files have no such permission.
    fn set_executable(&self, path: &Path) -> io::Result<()>;
}

/// The real filesystem, through [`std::fs`].
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct Real;

impl Filesystem for Real {
    type File = File;

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    fn open(&self, path: &Path) -> io::Result<File> {
        File::open(path)
    }

    fn create(&self, path: &Path) -> io::Result<File> {
        File::create(path)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir_all(path)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    #[cfg(unix)]
    fn set_executable(&self, path: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
    }

    #[cfg(not(unix))]
    fn set_executable(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(any(test, feature = "terrarium09", feature = "terrarium-core1"))]
macro_rules! terrarium {
    ($terrarium:ident, $set_mode:expr) => {
        impl Filesystem for $terrarium::Filesystem {
            type File = $terrarium::File;

            fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
                self.canonicalize(path)
            }

            fn open(&self, path: &Path) -> io::Result<Self::File> {
                self.open(path)
            }

            fn create(&self, path: &Path) -> io::Result<Self::File> {
                // The `create` of 0.9 fails if there already is a file.
                self.open_with(
                    path,
                    $terrarium::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true),
                )
            }

            fn create_dir_all(&self, path: &Path) -> io::Result<()> {
                self.create_dir_all(path)
            }

            fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
                self.remove_dir_all(path)
            }

            fn remove_file(&self, path: &Path) -> io::Result<()> {
                self.remove_file(path)
            }

            fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
                self.rename(from, to)
            }

            #[cfg(unix)]
            fn set_executable(&self, path: &Path) -> io::Result<()> {
                let set_mode: fn(&Self, &Path, u32) -> io::Result<()> = $set_mode;
                set_mode(self, path, 0o755)
            }

            #[cfg(not(unix))]
            fn set_executable(&self, _: &Path) -> io::Result<()> {
                Ok(())
            }
        }
    };
}

#[cfg(any(test, feature = "terrarium09"))]
terrarium!(terrarium09, |fs, path, mode| fs.set_mode(path, mode));

#[cfg(any(test, feature = "terrarium-core1"))]
terrarium!(terrarium_core1, |fs, path, mode| {
    use terrarium_core1::unix::PermissionsExt;

    fs.set_permissions(path, terrarium_core1::Permissions::from_mode(mode))
});

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    /// What an update relies on, for any filesystem with an empty directory.
    fn conforms(fs: &impl Filesystem, dir: &Path) {
        let read = |path: &Path| {
            let mut data = Vec::new();
            fs.open(path).unwrap().read_to_end(&mut data).unwrap();
            data
        };

        let work = dir.join("a").join("b");
        fs.create_dir_all(&work).unwrap();
        fs.create_dir_all(&work).unwrap();
        assert_eq!(
            fs.canonicalize(&work.join("..").join("b")).unwrap(),
            fs.canonicalize(&work).unwrap()
        );

        let (one, two) = (work.join("one"), work.join("two"));
        fs.create(&one).unwrap().write_all(b"longer").unwrap();
        fs.create(&one).unwrap().write_all(b"one").unwrap();
        assert_eq!(read(&one), b"one");

        fs.set_executable(&one).unwrap();
        fs.create(&two).unwrap().write_all(b"two").unwrap();
        fs.rename(&one, &two).unwrap();
        assert_eq!(read(&two), b"one");

        for error in [
            fs.open(&one).err(),
            fs.remove_file(&one).err(),
            fs.canonicalize(&one).err(),
        ] {
            assert_eq!(error.unwrap().kind(), io::ErrorKind::NotFound);
        }

        fs.remove_file(&two).unwrap();
        assert!(fs.open(&two).is_err());

        fs.create(&one).unwrap();
        fs.remove_dir_all(&dir.join("a")).unwrap();
        assert!(fs.canonicalize(&work).is_err());
    }

    #[test]
    fn real() {
        let dir =
            std::env::temp_dir().join(alloc::format!("reinstallme-fs-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        conforms(&Real, &dir);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let path = dir.join("run");
            std::fs::write(&path, b"").unwrap();
            Real.set_executable(&path).unwrap();
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn terrarium() {
        let fs = terrarium09::Filesystem::from(terrarium09::Memory::new());
        fs.create_dir_all("/dir").unwrap();
        conforms(&fs, Path::new("/dir"));
    }

    #[test]
    fn terrarium_core() {
        let fs = terrarium010::Filesystem::from(terrarium010::Memory::new());
        fs.create_dir_all("/dir").unwrap();
        conforms(&fs, Path::new("/dir"));

        #[cfg(unix)]
        {
            use terrarium010::unix::PermissionsExt;

            fs.write("/dir/run", b"").unwrap();
            Filesystem::set_executable(&fs, Path::new("/dir/run")).unwrap();
            let mode = fs.metadata("/dir/run").unwrap().permissions().mode();
            assert_eq!(mode, 0o755);
        }
    }
}

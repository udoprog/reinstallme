//! Stands in for the programs `install.sh` runs, as the one it is named after
//! when run.
//!
//! `curl` and `wget` answer from files: `https://<host>/<path>` is
//! `$STAND_IN_ROOT/<host>/<path>`, and every URL asked for is added to
//! `$STAND_IN_ROOT/requests`. Beside a file, `<file>.cut` makes the transfer
//! fail once the file has been sent, and `<file>.signal` holds a signal which
//! is then sent to the script.
//!
//! `cp` runs out of space halfway. `mv` renames within one directory and what
//! is below it, and then sends the script `$STAND_IN_SIGNAL`. `uname` names the
//! system `$STAND_IN_OS`.

use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = env::args_os();
    let program = args.next().map(PathBuf::from).unwrap_or_default();
    let args = args.collect::<Vec<_>>();

    let result = match program.file_name().and_then(|name| name.to_str()) {
        Some("curl") => curl(&args),
        Some("wget") => wget(&args),
        Some("cp") => cp(&args),
        Some("mv") => mv(&args),
        Some("uname") => uname(&args),
        name => Err(io::Error::other(format!("cannot stand in for {name:?}"))),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", program.display());
            ExitCode::FAILURE
        }
    }
}

fn unexpected(args: &[OsString]) -> io::Error {
    io::Error::other(format!("unexpected arguments {args:?}"))
}

fn curl(args: &[OsString]) -> io::Result<()> {
    match args {
        [flags, url] if flags == "-fsSL" => fetch(url, None),
        [flags, o, to, url] if flags == "-fsSL" && o == "-o" => fetch(url, Some(to)),
        _ => Err(unexpected(args)),
    }
}

fn wget(args: &[OsString]) -> io::Result<()> {
    match args {
        [q, o, to, url] if q == "-q" && o == "-O" => fetch(url, Some(to).filter(|to| *to != "-")),
        _ => Err(unexpected(args)),
    }
}

fn cp(args: &[OsString]) -> io::Result<()> {
    let [from, to] = args else {
        return Err(unexpected(args));
    };

    let data = fs::read(from)?;
    let (half, _) = data.split_at(data.len() / 2);
    fs::write(to, half)?;
    Err(io::Error::from(io::ErrorKind::StorageFull))
}

fn mv(args: &[OsString]) -> io::Result<()> {
    let (from, to) = match args {
        [f, from, to] if f == "-f" => (Path::new(from), Path::new(to)),
        _ => return Err(unexpected(args)),
    };

    if !to.parent().is_some_and(|dir| from.starts_with(dir)) {
        return Err(io::Error::from(io::ErrorKind::CrossesDevices));
    }

    fs::rename(from, to)?;

    match env::var("STAND_IN_SIGNAL") {
        Ok(signal) => signal_script(&signal),
        Err(_) => Ok(()),
    }
}

fn uname(args: &[OsString]) -> io::Result<()> {
    match args {
        [s] if s == "-s" => println!("{}", env::var("STAND_IN_OS").map_err(io::Error::other)?),
        [m] if m == "-m" => println!("x86_64"),
        _ => return Err(unexpected(args)),
    }

    Ok(())
}

fn fetch(url: &OsString, to: Option<&OsString>) -> io::Result<()> {
    let root = env::var_os("STAND_IN_ROOT")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("STAND_IN_ROOT is not set"))?;

    let url = url
        .to_str()
        .ok_or_else(|| io::Error::other("the URL is not UTF-8"))?;

    let mut requests = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("requests"))?;
    writeln!(requests, "{url}")?;

    let path = url
        .strip_prefix("https://")
        .ok_or_else(|| io::Error::other(format!("{url} is not an https:// URL")))?;
    let path = root.join(path);
    let data = fs::read(&path)?;

    match to {
        Some(to) => fs::write(to, data)?,
        None => io::stdout().write_all(&data)?,
    }

    if let Ok(signal) = fs::read_to_string(beside(&path, ".signal")) {
        signal_script(signal.trim())?;
    }

    if beside(&path, ".cut").exists() {
        return Err(io::Error::other("the transfer was cut"));
    }

    Ok(())
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

#[cfg(unix)]
fn signal_script(signal: &str) -> io::Result<()> {
    let status = std::process::Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(std::os::unix::process::parent_id().to_string())
        .status()?;

    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("kill failed"))
    }
}

#[cfg(not(unix))]
fn signal_script(_: &str) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

//! Offline verifier for a hash-pinned, independently provisioned Kindle
//! bootstrap. No runtime key, URL or executable path can be supplied.
use std::{env, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if let [flag, root, digest, launcher, verifier, version] = args.as_slice()
        && flag == "--install"
        && verso_update::admission::admits_install(Path::new(root), digest, launcher, verifier, version)
    {
        return ExitCode::SUCCESS;
    }
    if let [root, digest, launcher, verifier, version] = args.as_slice()
        && verso_update::admission::admits(Path::new(root), digest, launcher, verifier, version)
    {
        return ExitCode::SUCCESS;
    }
    ExitCode::FAILURE
}

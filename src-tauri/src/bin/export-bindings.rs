//! `export-bindings <folder>`: writes `bindings.ts` and `schemas.ts` into `folder`.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: export-bindings <folder>");
        return ExitCode::FAILURE;
    };
    match caldr_lib::export_bindings(&folder) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("export-bindings: {error}");
            ExitCode::FAILURE
        }
    }
}

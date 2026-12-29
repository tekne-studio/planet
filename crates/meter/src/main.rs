//! `meter <module.wasm> <out.wasm>`: the module with its budget.

use std::process::ExitCode;

fn main() -> ExitCode {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &paths[..] else {
        eprintln!("meter <module.wasm> <out.wasm>");
        return ExitCode::FAILURE;
    };
    let made = std::fs::read(from)
        .map_err(|why| why.to_string())
        .and_then(|wasm| meter::metered(&wasm))
        .and_then(|wasm| std::fs::write(to, wasm).map_err(|why| why.to_string()));
    match made {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{from}: {why}");
            ExitCode::FAILURE
        }
    }
}

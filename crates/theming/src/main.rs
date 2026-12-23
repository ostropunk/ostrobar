//! `ostrobar-theming <folder to write in> <folder of templates>` gives the other apps the bar's theme. It
//! reads the order as JSON from its standard input. With `--apps` before the folders, it changes nothing and
//! only prints which apps are installed and what they need. `ostrobar-theming fetch` is the same as `ostrobar
//! fetch`.

use ostrobar_theming::{apply, desk::Desk, fetch, order::Order, reach};
use std::{env, io, process::ExitCode};

fn main() -> ExitCode {
    if env::args_os().nth(1).is_some_and(|first| first == "fetch") {
        let given: Vec<_> = env::args().skip(2).collect();
        return match fetch::run(&given) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                eprintln!("ostrobar fetch: {why}");
                ExitCode::FAILURE
            }
        };
    }
    let only_tell = env::args_os().nth(1).is_some_and(|first| first == "--apps");
    let mut folders = env::args_os().skip(if only_tell { 2 } else { 1 }).map(Into::into);
    let (Some(out), Some(templates)) = (folders.next(), folders.next()) else {
        eprintln!("ostrobar-theming [--apps] <folder to write in> <folder of templates>, the order on stdin");
        return ExitCode::FAILURE;
    };
    let Some(desk) = Desk::new(out, templates) else {
        eprintln!("no home folder: HOME isn't set");
        return ExitCode::FAILURE;
    };
    if only_tell {
        println!("{}", serde_json::json!(reach::installed(&desk)));
        return ExitCode::SUCCESS;
    }
    let order: Order = match serde_json::from_reader(io::stdin().lock()) {
        Ok(order) => order,
        Err(e) => {
            eprintln!("the order can't be read: {e}");
            return ExitCode::FAILURE;
        }
    };
    for said in apply(&desk, &order) {
        match said {
            Ok(done) => println!("{done}"),
            Err(wrong) => eprintln!("{wrong}"),
        }
    }
    ExitCode::SUCCESS
}

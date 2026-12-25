//! `ostrobar-theming <folder to write in> <folder of templates>` gives the other apps the bar's theme. It
//! reads the request as JSON from its standard input. With `--apps` before the folders, it changes nothing and
//! only prints which apps are installed and what they need. `ostrobar-theming fetch` is the same as `ostrobar
//! fetch`.

use ostrobar_theming::{apply_theme, desk::Desk, fetch, reach, theme_request::ThemeRequest};
use std::{env, io, process::ExitCode};

fn main() -> ExitCode {
    if env::args_os().nth(1).is_some_and(|argument| argument == "fetch") {
        let arguments: Vec<_> = env::args().skip(2).collect();
        return match fetch::run(&arguments) {
            Ok(()) => ExitCode::SUCCESS,
            Err(problem) => {
                eprintln!("ostrobar fetch: {problem}");
                ExitCode::FAILURE
            }
        };
    }
    let only_list = env::args_os().nth(1).is_some_and(|argument| argument == "--apps");
    let mut folders = env::args_os().skip(if only_list { 2 } else { 1 }).map(Into::into);
    let (Some(output_folder), Some(template_folder)) = (folders.next(), folders.next()) else {
        eprintln!(
            "ostrobar-theming [--apps] <folder to write in> <folder of templates>, the request on stdin"
        );
        return ExitCode::FAILURE;
    };
    let Some(desk) = Desk::new(output_folder, template_folder) else {
        eprintln!("no home folder: HOME isn't set");
        return ExitCode::FAILURE;
    };
    if only_list {
        println!("{}", serde_json::json!(reach::installed_apps(&desk)));
        return ExitCode::SUCCESS;
    }
    let theme_request: ThemeRequest = match serde_json::from_reader(io::stdin().lock()) {
        Ok(theme_request) => theme_request,
        Err(e) => {
            eprintln!("the request can't be read: {e}");
            return ExitCode::FAILURE;
        }
    };
    for result in apply_theme(&desk, &theme_request) {
        match result {
            Ok(message) => println!("{message}"),
            Err(problem) => eprintln!("{problem}"),
        }
    }
    ExitCode::SUCCESS
}

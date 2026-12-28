use std::process::ExitCode;

fn main() -> ExitCode {
    let result = rik::cli::parse(std::env::args().skip(1).collect()).and_then(rik::app::run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            rik::ui::report(&error);
            ExitCode::FAILURE
        }
    }
}

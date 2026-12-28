use eframe::egui;
use rik::device::Device;
use rik::error::{Error, Result};
use rik::frontend::{Frontend, Level};
use rik::shell::CommandSpec;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::process::{Child, Stdio};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const LOG_LIMIT: usize = 2000;
const LINE_LIMIT: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Menu { title: String, status: Vec<String>, options: Vec<String> },
    Confirm { prompt: String, details: Vec<String>, default: bool },
    Ask { prompt: String, secret: bool },
    Pause,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Response {
    Choice(usize),
    Yes(bool),
    Text(String),
    Done,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub level: Level,
    pub text: String,
    // a progress line that the next update overwrites
    pub transient: bool,
    // grows with every line, so the window can tell which lines are new
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub struct Countdown {
    pub text: String,
    pub left: u32,
    pub total: u32,
    pub at: Instant,
}

#[derive(Default)]
pub struct State {
    pub log: VecDeque<Line>,
    // counts every request, so the window can restart its animations and clear its fields
    pub serial: u64,
    pub request: Option<Request>,
    response: Option<Response>,
    pub device: Option<Device>,
    pub running: Option<String>,
    pub countdown: Option<Countdown>,
    pub cancel: bool,
    pub quit: bool,
    pub finished: Option<std::result::Result<(), String>>,
    pub seq: u64,
}

impl State {
    pub fn push(&mut self, level: Level, text: &str, transient: bool) {
        let text = clean(text);
        if text.is_empty() {
            return;
        }
        if self.log.back().is_some_and(|line| line.transient) {
            self.log.pop_back();
        }
        self.seq += 1;
        self.log.push_back(Line { level, text, transient, seq: self.seq });
        while self.log.len() > LOG_LIMIT {
            self.log.pop_front();
        }
    }
}

// drops terminal color sequences and control characters from tool output
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            }
        } else if c == '\t' {
            out.push_str("    ");
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out.trim_end().to_string()
}

// the last "NN%" of a line, for the progress bar
pub fn percent(text: &str) -> Option<f32> {
    let end = text.rfind('%')?;
    let head = &text[..end];
    let start = head.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map_or(0, |i| i + head[i..].chars().next().map_or(1, char::len_utf8));
    let value: f32 = head[start..].parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value / 100.0)
}

pub struct Bridge {
    state: Mutex<State>,
    wake: Condvar,
    ctx: egui::Context,
}

impl Bridge {
    pub fn new(ctx: egui::Context) -> Self {
        Self { state: Mutex::new(State::default()), wake: Condvar::new(), ctx }
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        // the window still needs the last log lines after a worker panic
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let value = change(&mut self.lock());
        self.wake.notify_all();
        self.ctx.request_repaint();
        value
    }

    pub fn respond(&self, response: Response) {
        self.update(|state| {
            if state.request.take().is_some() {
                state.response = Some(response);
            }
        });
    }

    pub fn stop(&self) {
        self.update(|state| state.cancel = true);
    }

    pub fn quit(&self) {
        self.update(|state| {
            state.quit = true;
            state.cancel = true;
        });
    }

    pub fn finish(&self, result: Result<()>) {
        self.update(|state| {
            state.request = None;
            state.finished = Some(result.map_err(|error| error.to_string()));
        });
    }

    // blocks the worker until the window answers
    fn ask_window(&self, request: Request) -> Result<Response> {
        self.update(|state| {
            state.serial += 1;
            state.request = Some(request);
            state.response = None;
            state.countdown = None;
            state.running = None;
            state.cancel = false;
        });
        let mut state = self.lock();
        loop {
            if state.quit {
                return Err(Error::new("Quit"));
            }
            match state.response.take() {
                Some(Response::Cancel) => return Err(Error::new("Action canceled")),
                Some(response) => return Ok(response),
                None => state = self.wake.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner),
            }
        }
    }

    fn pump(&self, mut source: impl Read, level: Level) {
        let mut chunk = [0u8; 4096];
        let mut line = Vec::new();
        loop {
            let read = match source.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    self.update(|state| state.push(Level::Warn, &format!("cannot read the tool output: {error}"), false));
                    break;
                }
            };
            for &byte in &chunk[..read] {
                if byte == b'\n' || byte == b'\r' || line.len() >= LINE_LIMIT {
                    if !line.is_empty() {
                        let text = String::from_utf8_lossy(&line).into_owned();
                        self.update(|state| state.push(level, &text, byte == b'\r'));
                        line.clear();
                    }
                }
                if byte != b'\n' && byte != b'\r' {
                    line.push(byte);
                }
            }
        }
        if !line.is_empty() {
            let text = String::from_utf8_lossy(&line).into_owned();
            self.update(|state| state.push(level, &text, false));
        }
    }
}

// give sshfs time to unmount before sending SIGKILL
fn stop_child(child: &mut Child) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let asked = std::process::Command::new("kill").arg(child.id().to_string()).status();
        if asked.is_ok_and(|status| status.success()) {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(2) {
                if child.try_wait()?.is_some() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    child.kill()
}

impl Frontend for Bridge {
    fn line(&self, level: Level, text: &str) {
        self.update(|state| {
            for part in text.split('\n') {
                state.push(level, part, false);
            }
        });
    }

    fn menu(&self, title: &str, status: &[String], options: &[&str]) -> Result<usize> {
        let request = Request::Menu {
            title: title.to_string(),
            status: status.to_vec(),
            options: options.iter().map(|option| option.to_string()).collect(),
        };
        match self.ask_window(request)? {
            Response::Choice(index) if index < options.len() => Ok(index),
            _ => Err(Error::new("Action canceled")),
        }
    }

    fn confirm(&self, prompt: &str, details: &[String], default: bool) -> Result<bool> {
        match self.ask_window(Request::Confirm { prompt: prompt.to_string(), details: details.to_vec(), default })? {
            Response::Yes(yes) => Ok(yes),
            _ => Err(Error::new("Action canceled")),
        }
    }

    fn ask(&self, prompt: &str, secret: bool) -> Result<String> {
        match self.ask_window(Request::Ask { prompt: prompt.to_string(), secret })? {
            Response::Text(text) => Ok(text),
            _ => Err(Error::new("Action canceled")),
        }
    }

    fn pause(&self) -> Result<()> {
        self.ask_window(Request::Pause).map(|_| ())
    }

    fn device(&self, device: &Device) {
        self.update(|state| state.device = Some(device.clone()));
    }

    fn countdown(&self, text: &str, left: u32, total: u32) {
        self.update(|state| state.countdown = Some(Countdown { text: text.to_string(), left, total, at: Instant::now() }));
    }

    fn run(&self, command: &CommandSpec) -> Result<i32> {
        let program = command.program.display().to_string();
        let name = command.program.file_name().map_or_else(|| program.clone(), |name| name.to_string_lossy().into_owned());
        if self.lock().cancel {
            return Err(Error::new("Action canceled"));
        }
        let mut process = command.command();
        process.stdin(if command.stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        process.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = process.spawn().map_err(|error| Error::new(format!("cannot run {program}: {error}")))?;
        self.update(|state| {
            state.running = Some(name);
            state.countdown = None;
        });
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stdin = child.stdin.take();
        let result = std::thread::scope(|scope| {
            if let Some(stdout) = stdout {
                scope.spawn(|| self.pump(stdout, Level::Plain));
            }
            if let Some(stderr) = stderr {
                scope.spawn(|| self.pump(stderr, Level::Plain));
            }
            if let (Some(mut stdin), Some(bytes)) = (stdin, command.stdin.as_ref()) {
                let program = &program;
                scope.spawn(move || {
                    if let Err(error) = stdin.write_all(bytes) {
                        self.line(Level::Warn, &format!("cannot write to {program}: {error}"));
                    }
                });
            }
            loop {
                if let Some(status) = child.try_wait()? {
                    return Ok::<_, std::io::Error>(status.code().unwrap_or(-1));
                }
                if self.lock().cancel {
                    stop_child(&mut child)?;
                    child.wait()?;
                    return Ok(-1);
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        });
        self.update(|state| state.running = None);
        let code = result.map_err(|error| Error::new(format!("cannot wait for {program}: {error}")))?;
        if self.lock().cancel {
            return Err(Error::new("Action canceled"));
        }
        Ok(code)
    }

    fn cancelled(&self) -> bool {
        self.lock().cancel
    }

    fn quitting(&self) -> bool {
        self.lock().quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn bridge() -> Arc<Bridge> {
        Arc::new(Bridge::new(egui::Context::default()))
    }

    fn answer(bridge: &Arc<Bridge>, response: Response) -> std::thread::JoinHandle<Request> {
        let bridge = bridge.clone();
        std::thread::spawn(move || loop {
            let request = bridge.lock().request.clone();
            if let Some(request) = request {
                bridge.respond(response);
                return request;
            }
            std::thread::sleep(Duration::from_millis(2));
        })
    }

    #[test]
    fn a_menu_waits_for_the_choice() {
        let bridge = bridge();
        let window = answer(&bridge, Response::Choice(1));
        assert_eq!(bridge.menu("Main Menu", &[], &["A", "B"]).unwrap(), 1);
        assert!(matches!(window.join().unwrap(), Request::Menu { .. }));
    }

    #[test]
    fn a_choice_outside_the_menu_and_a_cancel_are_errors() {
        let bridge = bridge();
        let window = answer(&bridge, Response::Choice(7));
        assert!(bridge.menu("Main Menu", &[], &["A"]).is_err());
        window.join().unwrap();
        let window = answer(&bridge, Response::Cancel);
        assert!(bridge.ask("Enter:", false).is_err());
        window.join().unwrap();
    }

    #[test]
    fn quitting_releases_a_waiting_worker() {
        let bridge = bridge();
        let other = bridge.clone();
        let window = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            other.quit();
        });
        assert!(bridge.pause().is_err());
        window.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn tool_output_reaches_the_log() {
        let bridge = bridge();
        let command = CommandSpec::new("cat").input(b"one\n10%\r90%\rtwo\n".to_vec());
        assert_eq!(bridge.run(&command).unwrap(), 0);
        let state = bridge.lock();
        let text: Vec<&str> = state.log.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(text, ["one", "two"]);
        assert!(state.running.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn stop_ends_a_running_tool() {
        let bridge = bridge();
        let other = bridge.clone();
        let window = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            other.stop();
        });
        let start = Instant::now();
        assert!(bridge.run(&CommandSpec::new("sleep").arg("20")).is_err());
        assert!(start.elapsed() < Duration::from_secs(10));
        window.join().unwrap();
    }

    #[test]
    fn output_is_cleaned_and_progress_is_read() {
        assert_eq!(clean("\u{1b}[92m[Log] ok\u{1b}[0m \t"), "[Log] ok");
        assert_eq!(percent("[#1 1.2GiB/2.0GiB(61%) CN:16]"), Some(0.61));
        assert_eq!(percent(" 42.5%"), Some(0.425));
        assert_eq!(percent("no number %"), None);
        assert_eq!(percent("100 files"), None);
    }
}

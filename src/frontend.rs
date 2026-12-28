use crate::device::Device;
use crate::error::Result;
use crate::shell::CommandSpec;
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Plain,
    Log,
    Warn,
    Error,
    Trace,
}

pub trait Frontend: Send + Sync {
    fn line(&self, level: Level, text: &str);
    // menus, prompts and countdowns keep their english text until the frontend draws them
    fn menu(&self, title: &str, status: &[String], options: &[&str]) -> Result<usize>;
    fn confirm(&self, prompt: &str, details: &[String], default: bool) -> Result<bool>;
    fn ask(&self, prompt: &str, secret: bool) -> Result<String>;
    fn pause(&self) -> Result<()>;
    fn device(&self, device: &Device);
    fn countdown(&self, text: &str, left: u32, total: u32);
    // return the child exit code after both output streams close
    fn run(&self, command: &CommandSpec) -> Result<i32>;
    // checked by the waiting loops so a stop button ends them
    fn cancelled(&self) -> bool;
    // the window is closing, menus must unwind instead of reporting and continuing
    fn quitting(&self) -> bool;
}

static FRONTEND: OnceLock<Arc<dyn Frontend>> = OnceLock::new();

// the first frontend stays for the life of the process
pub fn install(frontend: Arc<dyn Frontend>) -> bool {
    FRONTEND.set(frontend).is_ok()
}

pub fn quitting() -> bool {
    get().is_some_and(|front| front.quitting())
}

pub fn get() -> Option<&'static Arc<dyn Frontend>> {
    FRONTEND.get()
}

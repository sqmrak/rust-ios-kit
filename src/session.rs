use crate::cli::Options;
use crate::config::Paths;
use crate::device::Device;
use crate::error::Result;
use crate::platform::Platform;
use crate::tools::Toolbox;

// the session replaces its device after a mode change
pub struct Session<'a> {
    pub paths: &'a Paths,
    pub platform: &'a Platform,
    pub tools: &'a Toolbox,
    pub device: Device,
    pub opts: Options,
    pub target: crate::restore::Target,
}

impl<'a> Session<'a> {
    pub fn new(
        paths: &'a Paths,
        platform: &'a Platform,
        tools: &'a Toolbox,
        device: Device,
        opts: Options,
    ) -> Self {
        Self { paths, platform, tools, device, opts, target: crate::restore::Target::default() }
    }

    pub fn refresh(&mut self) -> Result<()> {
        let entry = crate::device::Entry {
            product: Some(self.device.product.clone()).filter(|p| !p.is_empty()),
            model: Some(self.device.model.clone()).filter(|m| !m.is_empty()),
            ecid: self.device.ecid.map(|v| v.to_string()),
            manual: false,
            no_device: self.device.mode == crate::device::Mode::None,
            sshrd_menu: false,
            pwned_recovery: false,
        };
        let detect = crate::device::Detect {
            paths: self.paths,
            platform: self.platform,
            tools: self.tools,
            entry,
        };
        self.device = detect.run()?;
        if let Some(front) = crate::frontend::get() {
            front.device(&self.device);
        }
        Ok(())
    }

    pub fn needs_mode(&self, mode: crate::device::Mode, why: &str) -> Result<()> {
        if self.device.mode == mode {
            return Ok(());
        }
        Err(crate::error::Error::new(format!(
            "{} requires the device in {} mode, it is in {}",
            why,
            mode.as_str(),
            self.device.mode.as_str()
        )))
    }
}

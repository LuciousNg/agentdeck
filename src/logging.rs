/// Minimal diagnostic logger writing structured lines to stderr when verbose mode is enabled.
#[derive(Debug, Clone, Copy)]
pub struct Logger {
    verbose: bool,
}

impl Logger {
    pub const fn new(verbose: bool) -> Self {
        Self { verbose }
    }

    pub fn debug(&self, component: &str, message: &str) {
        if self.verbose {
            eprintln!("[debug][{component}] {message}");
        }
    }
}

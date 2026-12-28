//! What the node refuses, on stderr: a client is never told, so its test would only see silence.

struct Refusals;

impl log::Log for Refusals {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == "sw_node"
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("sw-node: {}", record.args());
        }
    }

    fn flush(&self) {}
}

pub fn show() -> Result<(), String> {
    log::set_logger(&Refusals).map_err(|e| e.to_string())?;
    log::set_max_level(log::LevelFilter::Info);
    Ok(())
}

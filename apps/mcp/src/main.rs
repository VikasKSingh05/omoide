use omoide_core::mcp;
use omoide_core::{ForegroundProvider, Settings, Store};
use omoide_windows::WindowsForegroundProvider;

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let settings = Settings::load();
    if !mcp::enabled(&settings) {
        return Err(
            "MCP access is disabled. Enable it in Omoide -> Settings, or set OMOIDE_MCP_ENABLED=1 for a one-off run.".to_owned(),
        );
    }
    let store = Store::open(settings.db_path(), settings.blobs_dir())?;
    store.cleanup(settings.retention_days)?;
    let foreground = WindowsForegroundProvider.current().name;
    mcp::serve(&store, &settings, &foreground)
}

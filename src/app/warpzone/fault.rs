//! *(VERA, Warpzone fork)* Real faults of the Warpzone build go to
//! the maintainer's fault queue: panics and failed warp switches. Fire and
//! forget, never blocking play; no names, accounts or paths beyond VERA's own
//! messages. The address is compiled in only for builds that set
//! `VERA_FAULT_REPORT_URL` at build time (with `VERA_FAULT_REPORT_FIELDS`, a
//! JSON object of extra fields the receiver needs); other builds report
//! nothing.

use std::time::Duration;

const URL: Option<&str> = option_env!("VERA_FAULT_REPORT_URL");
const FIELDS: Option<&str> = option_env!("VERA_FAULT_REPORT_FIELDS");

fn source() -> String {
    format!(
        "VERA20k {} (Warpzone build, {}/{})",
        option_env!("VERA_WZ_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

fn post(title: &str, detail: &str) -> Option<()> {
    let url = URL?;
    let mut body = serde_json::json!({
        "kind": "bug",
        "title": title.chars().take(150).collect::<String>(),
        "detail": detail.chars().take(8000).collect::<String>(),
        "source": source(),
    });
    if let Some(serde_json::Value::Object(extra)) =
        FIELDS.and_then(|fields| serde_json::from_str(fields).ok())
    {
        body.as_object_mut()?.extend(extra);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4)))
        .build()
        .into();
    agent
        .post(url)
        .header("content-type", "application/json")
        .send(body.to_string())
        .ok()
        .map(|_| ())
}

/// In the background.
pub(crate) fn report(title: String, detail: String) {
    if URL.is_none() {
        return;
    }
    log::warn!("Reporting fault: {title}");
    std::thread::spawn(move || post(&title, &detail));
}

/// Panics: reported before the process ends.
pub(crate) fn install_panic_report() {
    if URL.is_none() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let title = format!("Panic: {}", info.to_string().lines().next().unwrap_or(""));
        let detail = format!("{info}\n\n{backtrace}");
        // The process may end right after this hook: wait (briefly) here.
        let _ = std::thread::spawn(move || post(&title, &detail)).join();
        previous(info);
    }));
}

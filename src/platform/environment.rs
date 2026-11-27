use std::{env, ffi::OsString};

pub fn configured(name: &str) -> Option<(String, OsString)> {
    if let Some(value) = env::var_os(name) {
        return Some((name.to_owned(), value));
    }
    // Accept the previous names on upgraded installations.
    let suffix = name.strip_prefix("LOCAL_LLM_NOTEBOOK_")?;
    let legacy = format!("LOCAL_NOTEBOOK_{suffix}");
    env::var_os(&legacy).map(|value| (legacy, value))
}

pub fn value(name: &str) -> Option<OsString> {
    configured(name).map(|(_, value)| value)
}

pub fn text(name: &str) -> Option<String> {
    value(name)?.into_string().ok()
}

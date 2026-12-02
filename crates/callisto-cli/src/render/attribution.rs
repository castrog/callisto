use callisto_graph::config::{ConfigProvenance, ResolvedConfig};
use callisto_model::{ConfigKey, ReleaseTrigger};

pub fn attribution_line(key: &ConfigKey, cfg: &ResolvedConfig) -> String {
    let key_str = key.as_str();
    let formatted_key = if let Some((table, field)) = key_str.split_once('.') {
        format!("[{table}].{field}")
    } else {
        key_str.to_string()
    };

    let prov = cfg.provenance(key);
    // release-trigger is package-scoped and has no rendered value here; its real default is `changeset`, not "auto".
    let val = cfg.rendered_value(key).unwrap_or_else(|| {
        if key == &ConfigKey::RELEASE_TRIGGER {
            match ReleaseTrigger::default() {
                ReleaseTrigger::Changeset => "changeset".to_string(),
                ReleaseTrigger::Auto => "auto".to_string(),
            }
        } else {
            "auto".to_string()
        }
    });

    match prov {
        ConfigProvenance::Default => format!("governed by {formatted_key} = {val} (default)"),
        ConfigProvenance::Explicit => format!("governed by {formatted_key} = {val}"),
    }
}

#[cfg(test)]
mod tests;

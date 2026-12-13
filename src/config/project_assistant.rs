use laravel::config::Section;

#[derive(Debug, Clone, Section)]
struct ProjectAssistantConfig {
    #[env("COMPASIFY_OLLAMA_MODEL")]
    model: Option<String>,
}

pub fn local_model() -> Option<String> {
    laravel::config()
        .section::<ProjectAssistantConfig>()
        .model
        .as_deref()
        .map(|model| model.trim().to_owned())
        .filter(|model| !model.is_empty() && !model.to_ascii_lowercase().contains("cloud"))
}

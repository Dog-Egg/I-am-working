#[derive(Clone, Debug, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct LogMessage {
    pub timestamp: String,
    pub message: String,
}

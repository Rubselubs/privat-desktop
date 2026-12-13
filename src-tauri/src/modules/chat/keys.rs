//! API-nøkler lagres i Windows Credential Manager (Legitimasjonsbehandling),
//! ikke i settings.json. Windows krypterer dem for brukerkontoen din.
//! Du finner dem under Kontrollpanel → Legitimasjonsbehandling →
//! Windows-legitimasjon → "privat-desktop".

const SERVICE: &str = "privat-desktop";

fn account(provider: &str) -> Result<&'static str, String> {
    match provider {
        "claude" => Ok("claude-api-key"),
        "openai" => Ok("openai-api-key"),
        "groq" => Ok("groq-api-key"),
        "gemini" => Ok("gemini-api-key"),
        "github" => Ok("github-token"),
        other => Err(format!("Unknown provider: {other}")),
    }
}

fn entry(provider: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, account(provider)?).map_err(|e| e.to_string())
}

pub fn get(provider: &str) -> Option<String> {
    entry(provider).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

pub fn set(provider: &str, key: &str) -> Result<(), String> {
    entry(provider)?
        .set_password(key)
        .map_err(|e| format!("Couldn't save the key: {e}"))
}

pub fn delete(provider: &str) -> Result<(), String> {
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Couldn't delete the key: {e}")),
    }
}

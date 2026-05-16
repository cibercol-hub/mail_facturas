use anyhow::Result;
use yup_oauth2::{
    read_application_secret,
    InstalledFlowAuthenticator,
    InstalledFlowReturnMethod,
};

pub async fn authenticate() -> Result<String> {
    authenticate_scopes(&["https://www.googleapis.com/auth/gmail.readonly"]).await
}

pub async fn authenticate_scopes(scopes: &[&str]) -> Result<String> {
    let secret = read_application_secret("clientsecret.json")
        .await?;

    let auth = InstalledFlowAuthenticator::builder(
        secret,
        InstalledFlowReturnMethod::HTTPRedirect,
    )
    .persist_tokens_to_disk("token.json")
    .build()
    .await?;

    let token = auth.token(scopes).await?;
    Ok(token.token().unwrap_or("").to_string())
}

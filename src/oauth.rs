use anyhow::Result;
use yup_oauth2::{
    read_application_secret,
    InstalledFlowAuthenticator,
    InstalledFlowReturnMethod,
};

pub async fn authenticate() -> Result<String> {

    let secret = read_application_secret("clientsecret.json")
        .await?;

    let auth = InstalledFlowAuthenticator::builder(
        secret,
        InstalledFlowReturnMethod::HTTPRedirect,
    )
    .persist_tokens_to_disk("token.json")
    .build()
    .await?;

    let scopes = &[
        "https://www.googleapis.com/auth/gmail.readonly"
    ];

    let token = auth.token(scopes).await?;

    Ok(token.token().unwrap_or("").to_string())
}

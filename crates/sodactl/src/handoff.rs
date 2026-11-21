//! Transfer a current conversation through the existing sockets on A and B.
mod socket;
mod target;

#[cfg(test)]
async fn fixture_http() -> &'static reqwest::Client {
    static HTTP: tokio::sync::OnceCell<reqwest::Client> = tokio::sync::OnceCell::const_new();
    HTTP.get_or_init(|| async { crate::client::http(None).await.unwrap() })
        .await
}

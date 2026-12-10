#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tsukimi_service::server().await
}

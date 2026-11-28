#[tokio::main]
async fn main() -> anyhow::Result<()> {
    emc_server::init_redacted_tracing();
    emc_server::run_demo_loop().await
}

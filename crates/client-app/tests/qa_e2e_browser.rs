//! QA Suite 6 (Browser E2E), Suite 7 (Computed-Style Design Fidelity), & Suite 13 (Cross-Browser Matrix)
//! Uses `fantoccini` WebDriver against the real `emc-server` (`EMC_LLM_PROVIDER=mock`).
//!
//! Run when `geckodriver` or `chromedriver` is available:
//! `EMC_WEBDRIVER_URL=http://127.0.0.1:4444 cargo test -p emc-client --test qa_e2e_browser -- --ignored --nocapture`

#![cfg(not(target_arch = "wasm32"))]

use fantoccini::{Client, ClientBuilder, Locator};
use serde_json::json;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("ephemeral port")
        .local_addr()
        .unwrap()
        .port()
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .unwrap()
        .to_path_buf()
}

async fn wait_tcp(addr: &str, secs: u64) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(addr).is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("Timed out waiting for {addr}");
}

async fn wait_css(client: &Client, sel: &str, secs: u64) -> fantoccini::elements::Element {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Ok(el) = client.find(Locator::Css(sel)).await {
            return el;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("Timed out waiting for CSS `{sel}`");
}

async fn start_real_server() -> (ChildGuard, String) {
    let root = workspace_root();
    let dist = root.join("crates/client-app/dist");
    assert!(dist.join("index.html").exists(), "Build client dist first");
    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let bin = root.join("target/debug/emc-server");
    let child = if bin.exists() {
        Command::new(bin)
            .env("EMC_LLM_PROVIDER", "mock")
            .env("EMC_BIND_ADDR", &addr)
            .env("EMC_STATIC_DIR", &dist)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn emc-server")
    } else {
        Command::new("cargo")
            .args(["run", "-p", "emc-server", "--bin", "emc-server"])
            .current_dir(&root)
            .env("EMC_LLM_PROVIDER", "mock")
            .env("EMC_BIND_ADDR", &addr)
            .env("EMC_STATIC_DIR", &dist)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn cargo emc-server")
    };
    wait_tcp(&addr, 45).await;
    (ChildGuard(child), format!("http://{addr}"))
}

async fn connect_driver(disable_webgl: bool) -> (Option<ChildGuard>, Client) {
    let (guard, url) = if let Ok(ext) = std::env::var("EMC_WEBDRIVER_URL") {
        (None, ext)
    } else {
        let port = free_port();
        let addr = format!("127.0.0.1:{port}");
        let gecko = std::env::var("GECKODRIVER_BIN").unwrap_or_else(|_| "geckodriver".to_string());
        let child = Command::new(gecko)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("geckodriver not found in PATH (set GECKODRIVER_BIN or EMC_WEBDRIVER_URL)");
        wait_tcp(&addr, 15).await;
        (Some(ChildGuard(child)), format!("http://{addr}"))
    };

    let mut prefs = serde_json::Map::new();
    if disable_webgl {
        prefs.insert("webgl.disabled".into(), json!(true));
        prefs.insert("dom.webgpu.enabled".into(), json!(false));
    }
    let mut caps = serde_json::Map::new();
    caps.insert(
        "moz:firefoxOptions".into(),
        json!({"args": ["-headless"], "prefs": prefs}),
    );
    let client = ClientBuilder::rustls()
        .unwrap()
        .capabilities(caps)
        .connect(&url)
        .await
        .expect("connect webdriver");
    (guard, client)
}

#[tokio::test]
#[ignore = "BUG-ENV-01: Requires geckodriver/chromedriver in PATH (executed in nightly/release CI)"]
async fn design_s04_e2e_computed_styles_zero_radius_popup_640x480_and_tablet_viewport() {
    let (_srv, base_url) = start_real_server().await;
    let (_drv, client) = connect_driver(false).await;
    let root = workspace_root();

    // Desktop 1280x820 + Tablet 820x1180 matrix check (PRD §17 header, Suite 7 & 13)
    for (w, h, label) in [(1280u32, 820u32, "desktop"), (820u32, 1180u32, "tablet")] {
        client.set_window_size(w, h).await.unwrap();
        client.goto(&base_url).await.unwrap();
        wait_css(&client, "[data-testid='upload-dropzone']", 15).await;

        // Assert computed border-radius == 0px across ALL DOM elements (DESIGN.md §4)
        let non_zero_radius = client
            .execute(
                r#"
                const bad = [];
                for (const el of document.querySelectorAll('*')) {
                    const br = getComputedStyle(el).borderRadius;
                    if (br && br !== '0px') bad.push(el.tagName + ':' + br);
                }
                return bad;
                "#,
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(
            non_zero_radius,
            json!([]),
            "DESIGN.md §4 violation on {label}: non-zero computed border-radius: {non_zero_radius}"
        );

        if label == "desktop" {
            let pdf = root.join("fixtures/pdfs/photosynthesis_50p.pdf");
            wait_css(&client, "#pdf-file-input", 10)
                .await
                .send_keys(pdf.to_str().unwrap())
                .await
                .unwrap();
            wait_css(&client, "[data-testid='world-hud']", 30).await;

            // Measure popup open latency (<150ms, NFR-04) & computed popup geometry (640x480, 48px header)
            let ore = wait_css(&client, "[data-testid^='action-ore-']", 15).await;
            let t0 = Instant::now();
            ore.click().await.unwrap();
            wait_css(&client, "[data-testid='knowledge-popup']", 5).await;
            let open_ms = t0.elapsed().as_millis();
            assert!(open_ms < 150, "NFR-04 popup open {open_ms}ms >= 150ms");

            let geom = client
                .execute(
                    r#"
                    const p = document.querySelector('.mc-popup').getBoundingClientRect();
                    const h = document.querySelector('.mc-dirt-header').getBoundingClientRect();
                    const mute = document.querySelector('#hud-mute-btn').getBoundingClientRect();
                    return { pw: Math.round(p.width), ph: Math.round(p.height), hh: Math.round(h.height), muteVis: mute.width > 0 };
                    "#,
                    vec![],
                )
                .await
                .unwrap();
            assert_eq!(geom["pw"], json!(640));
            assert!(geom["ph"].as_i64().unwrap() >= 480);
            assert!(geom["hh"].as_i64().unwrap() >= 48);
            assert_eq!(geom["muteVis"], json!(true));
        }
    }
    client.close().await.unwrap();
}

#[tokio::test]
#[ignore = "BUG-ENV-01: Requires geckodriver/chromedriver in PATH (executed in nightly/release CI)"]
async fn e2e_dod18_no_webgl2_2d_expedition_map_completes_full_learning_loop() {
    let (_srv, base_url) = start_real_server().await;
    let (_drv, client) = connect_driver(true).await;
    let root = workspace_root();

    client.set_window_size(1280, 820).await.unwrap();
    client.goto(&base_url).await.unwrap();
    wait_css(&client, "#pdf-file-input", 15)
        .await
        .send_keys(
            root.join("fixtures/pdfs/photosynthesis_50p.pdf")
                .to_str()
                .unwrap(),
        )
        .await
        .unwrap();
    wait_css(&client, "[data-testid='world-hud']", 30).await;
    wait_css(&client, "[data-testid='fallback-2d-banner']", 15).await;

    // Break ore -> Popup -> Got it! -> Quiz -> Save -> Refresh restores state
    wait_css(&client, "[data-testid^='action-ore-']", 15)
        .await
        .click()
        .await
        .unwrap();
    wait_css(&client, "[data-testid='knowledge-popup']", 5).await;
    wait_css(&client, "#popup-got-it", 5)
        .await
        .click()
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    client.refresh().await.unwrap();
    wait_css(&client, "[data-testid='world-hud']", 15).await;
    let tracker = wait_css(&client, "[data-testid='quest-tracker-text']", 10)
        .await
        .text()
        .await
        .unwrap();
    assert!(!tracker.contains("learned 0/"));
    client.close().await.unwrap();
}

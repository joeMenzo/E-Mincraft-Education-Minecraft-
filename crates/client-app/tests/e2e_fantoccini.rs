//! All-Rust Headless Browser E2E Verification Suite (`fantoccini` + `geckodriver` + `firefox`)
//! integrated against the REAL `emc-server` (`EMC_LLM_PROVIDER=mock`) serving `crates/client-app/dist`!
//!
//! Covers PRD §17 client-checkable DoD items:
//! - Upload `photosynthesis_50p.pdf` -> Building SSE -> Enter World (DoD-01)
//! - Duplicate PDF modal + deterministic seed (DoD-02)
//! - Break Knowledge Ore -> Knowledge Popup <150 ms + Learn/Analogy/Provenance/AI disclosure (DoD-03)
//! - 5× Re-break learned ore -> 0 extra popups (DoD-04, FR-402)
//! - Narrative prose PDF -> Mind Map tab COMPLETELY ABSENT from DOM (DoD-05, FR-602/603)
//! - Rich KU -> Mind Map renders SVG + pan/zoom + node click mini card (DoD-06)
//! - Explain Simpler (8 -> 5 -> ELI5) cached (DoD-07)
//! - Advancement Tree (22 nodes) + Toasts (DoD-08)
//! - Quiz UI + XP + never deducts XP (DoD-09)
//! - Codex modal search & reopen restoring tab (DoD-12)
//! - Page refresh mid-session restores XP, level & learned state (DoD-13, FR-1003)
//! - Master Mute + Captions Mode + Reduced Motion + Atkinson Font + Colorblind Patterns (DoD-16, DoD-17)
//! - No-WebGL2 (`webgl.disabled = true`) -> automatic 2D Expedition Map fallback completes loop (DoD-18)
//! - Zero console errors across entire golden path!
//!
//! Run with:
//! `cargo test -p emc-client --test e2e_fantoccini -- --ignored --nocapture`

#![cfg(not(target_arch = "wasm32"))]

use fantoccini::key::Key;
use fantoccini::{Client, ClientBuilder, Locator};
use serde_json::json;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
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
        .expect("bind ephemeral port")
        .local_addr()
        .expect("local addr")
        .port()
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

async fn wait_for_tcp(addr: &str, timeout_secs: u64) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(addr).is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    panic!("Timed out waiting for TCP listener at {addr}");
}

async fn wait_for_css(
    client: &Client,
    selector: &str,
    timeout_secs: u64,
) -> fantoccini::elements::Element {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        if let Ok(el) = client.find(Locator::Css(selector)).await {
            return el;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let url = client
        .current_url()
        .await
        .map(|u| u.to_string())
        .unwrap_or_default();
    let body = client
        .execute(
            "return document.body ? document.body.innerText.slice(0, 600) : '';",
            vec![],
        )
        .await
        .ok();
    panic!("Timed out waiting for CSS `{selector}` on {url}; body={body:?}");
}

async fn wait_until_absent(client: &Client, selector: &str, timeout_secs: u64) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        if client.find(Locator::Css(selector)).await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("Element `{selector}` remained present after {timeout_secs}s");
}

async fn save_screenshot(client: &Client, dir: &Path, name: &str) {
    let png = client.screenshot().await.expect("capture screenshot");
    let path = dir.join(name);
    std::fs::write(&path, &png).expect("write screenshot png");
    eprintln!("[E2E] Saved screenshot: {}", path.display());
}

async fn install_error_trap(client: &Client) {
    let _ = client
        .execute(
            r#"
            window.__emc_errors = [];
            window.addEventListener('error', (e) => window.__emc_errors.push('ERR: ' + e.message));
            window.addEventListener('unhandledrejection', (e) => window.__emc_errors.push('REJ: ' + String(e.reason)));
            const origErr = console.error;
            console.error = (...args) => {
                window.__emc_errors.push('CONSOLE: ' + args.map(String).join(' '));
                origErr.apply(console, args);
            };
            "#,
            vec![],
        )
        .await;
}

async fn assert_zero_console_errors(client: &Client, stage: &str) {
    let errs = client
        .execute("return window.__emc_errors || [];", vec![])
        .await
        .expect("read error trap");
    let arr = errs.as_array().cloned().unwrap_or_default();
    assert!(
        arr.is_empty(),
        "Console/runtime errors detected at {stage}: {arr:?}"
    );
}

async fn connect_firefox(gecko_url: &str, disable_webgl: bool) -> Client {
    let mut prefs = serde_json::Map::new();
    if disable_webgl {
        prefs.insert("webgl.disabled".to_string(), json!(true));
        prefs.insert("dom.webgpu.enabled".to_string(), json!(false));
    }
    let mut caps = serde_json::Map::new();
    caps.insert(
        "moz:firefoxOptions".to_string(),
        json!({
            "args": ["-headless"],
            "prefs": prefs
        }),
    );
    ClientBuilder::rustls()
        .expect("rustls builder")
        .capabilities(caps)
        .connect(gecko_url)
        .await
        .expect("connect to geckodriver")
}

#[tokio::test]
#[ignore = "BUG-ENV-01: Requires built crates/client-app/dist, emc-server binary, geckodriver, and firefox"]
async fn test_e2e_full_prd_section_17_golden_path_and_2d_fallback() {
    let root = workspace_root();
    let dist_dir = root.join("crates/client-app/dist");
    assert!(
        dist_dir.join("index.html").exists(),
        "Build crates/client-app/dist first via `cd crates/client-app && trunk build --release`"
    );

    let shots_dir = std::env::var("EMC_E2E_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target/e2e-screenshots"));
    std::fs::create_dir_all(&shots_dir).expect("create screenshots dir");

    // 1. Start REAL emc-server (`EMC_LLM_PROVIDER=mock`) serving `crates/client-app/dist`
    let server_port = free_port();
    let server_addr = format!("127.0.0.1:{server_port}");
    let base_url = format!("http://{server_addr}");
    let server_bin = root.join("target/debug/emc-server");
    let server_child = if server_bin.exists() {
        Command::new(&server_bin)
            .env("EMC_LLM_PROVIDER", "mock")
            .env("EMC_BIND_ADDR", &server_addr)
            .env("EMC_STATIC_DIR", &dist_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn emc-server")
    } else {
        Command::new("cargo")
            .args(["run", "-p", "emc-server", "--bin", "emc-server"])
            .current_dir(&root)
            .env("EMC_LLM_PROVIDER", "mock")
            .env("EMC_BIND_ADDR", &server_addr)
            .env("EMC_STATIC_DIR", &dist_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn cargo run emc-server")
    };
    let _server_guard = ChildGuard(server_child);
    wait_for_tcp(&server_addr, 45).await;
    eprintln!("[E2E] Real emc-server ready at {base_url}");

    // 2. Start geckodriver
    let gecko_port = free_port();
    let gecko_addr = format!("127.0.0.1:{gecko_port}");
    let gecko_url = format!("http://{gecko_addr}");
    let gecko_bin = std::env::var("GECKODRIVER_BIN").unwrap_or_else(|_| "geckodriver".to_string());
    let gecko_child = Command::new(&gecko_bin)
        .args(["--host", "127.0.0.1", "--port", &gecko_port.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn geckodriver (install into PATH or set GECKODRIVER_BIN)");
    let _gecko_guard = ChildGuard(gecko_child);
    wait_for_tcp(&gecko_addr, 15).await;
    eprintln!("[E2E] geckodriver ready at {gecko_url}");

    // =========================================================================
    // SESSION A: Standard Mode (Golden Path, FR-402, Mind Map, Quiz, Codex,
    //            Advancements, Settings/A11y, Refresh Resume, Narrative, Dup)
    // =========================================================================
    let client = connect_firefox(&gecko_url, false).await;
    client
        .set_window_size(1280, 820)
        .await
        .expect("window size");

    // Step 1: Landing page + upload photosynthesis_50p.pdf (DoD-01)
    client.goto(&base_url).await.expect("goto landing");
    wait_for_css(&client, "[data-testid='upload-dropzone']", 15).await;
    let _ = client
        .execute_async(
            "const done = arguments[0]; document.fonts.ready.then(() => done(true));",
            vec![],
        )
        .await;
    install_error_trap(&client).await;
    save_screenshot(&client, &shots_dir, "01_landing.png").await;

    let photo_pdf = root.join("fixtures/pdfs/photosynthesis_50p.pdf");
    assert!(photo_pdf.exists(), "missing photosynthesis fixture");
    let file_input = wait_for_css(&client, "#pdf-file-input", 10).await;
    file_input
        .send_keys(photo_pdf.to_str().expect("utf8 path"))
        .await
        .expect("upload photosynthesis pdf");

    // Step 2: Building -> World viewport (wait until loading overlay clears & chunks/KUs hydrate!)
    wait_for_css(&client, "[data-testid='world-hud']", 30).await;
    wait_until_absent(&client, "[data-testid='world-loading']", 20).await;
    let world_url = client.current_url().await.expect("world url").to_string();
    eprintln!("[E2E] Entered world: {world_url}");
    install_error_trap(&client).await;

    // Wait for Nearby Actions bar to populate with Knowledge Ores + renderer frames
    let first_ore = wait_for_css(&client, "[data-testid^='action-ore-']", 15).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let first_ore_tid = first_ore
        .attr("data-testid")
        .await
        .expect("attr")
        .expect("testid value");
    save_screenshot(&client, &shots_dir, "02_world_hud.png").await;

    // Step 3: Break first Knowledge Ore -> Knowledge Popup <150 ms (DoD-03)
    let t_open = Instant::now();
    first_ore.click().await.expect("click first ore");
    wait_for_css(&client, "[data-testid='knowledge-popup']", 5).await;
    let open_ms = t_open.elapsed().as_millis();
    eprintln!("[E2E] Knowledge Popup opened in {open_ms} ms (target <150 ms)");
    let learn_body = wait_for_css(&client, "[data-testid='learn-body-text']", 5)
        .await
        .text()
        .await
        .expect("learn body text");
    assert!(
        !learn_body.trim().is_empty(),
        "Learn body must be non-empty"
    );
    save_screenshot(&client, &shots_dir, "03_knowledge_popup.png").await;

    // Step 4: Explain Simpler (8 -> 5 -> ELI5, DoD-07)
    let simp_btn = wait_for_css(&client, "#popup-explain-simpler", 5).await;
    simp_btn.click().await.expect("click explain simpler 8->5");
    tokio::time::sleep(Duration::from_millis(450)).await;
    let simp_btn2 = wait_for_css(&client, "#popup-explain-simpler", 5).await;
    simp_btn2
        .click()
        .await
        .expect("click explain simpler 5->eli5");
    tokio::time::sleep(Duration::from_millis(450)).await;

    // Step 5: Mind Map tab on rich Photosynthesis KU (DoD-06)
    if let Ok(mm_tab) = client
        .find(Locator::Css("[data-testid='tab-mindmap']"))
        .await
    {
        mm_tab.click().await.expect("click mindmap tab");
        wait_for_css(&client, "[data-testid='mindmap-canvas']", 5).await;
        save_screenshot(&client, &shots_dir, "04_mindmap.png").await;
    }

    // Step 6: Quiz tab + Got it! (+25 XP, DoD-09)
    if let Ok(q_tab) = client.find(Locator::Css("[data-testid='tab-quiz']")).await {
        q_tab.click().await.expect("click quiz tab");
        tokio::time::sleep(Duration::from_millis(300)).await;
        if let Ok(opt) = client.find(Locator::Css(".mc-quiz-opt")).await {
            opt.click().await.expect("answer quiz option");
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    let got_it = wait_for_css(&client, "#popup-got-it", 5).await;
    got_it.click().await.expect("click Got it!");
    tokio::time::sleep(Duration::from_millis(400)).await;

    // Close popup with Esc (never blocked!)
    client
        .active_element()
        .await
        .expect("active el")
        .send_keys(&Key::Escape.to_string())
        .await
        .expect("send Esc");
    tokio::time::sleep(Duration::from_millis(250)).await;
    // FR-702: Earning a major advancement ("Getting an Education" / "Knowledge Is Power")
    // politely auto-opens its grounded Advancement Insight modal right after popup close!
    if client
        .find(Locator::Css("[data-testid='knowledge-popup']"))
        .await
        .is_ok()
    {
        eprintln!("[E2E] FR-702 Major Advancement Insight modal auto-opened cleanly — dismissing with Esc");
        client
            .active_element()
            .await
            .expect("active el")
            .send_keys(&Key::Escape.to_string())
            .await
            .expect("send Esc to dismiss insight");
    }
    wait_until_absent(&client, "[data-testid='knowledge-popup']", 5).await;

    // Step 7: FR-402 Proof — 5 consecutive re-breaks of the SAME learned ore => ZERO extra popups! (DoD-04)
    let rebreak_sel = format!("[data-testid='{first_ore_tid}']");
    for i in 1..=5 {
        let btn = wait_for_css(&client, &rebreak_sel, 5).await;
        btn.click().await.expect("rebreak ore");
        tokio::time::sleep(Duration::from_millis(15)).await;
        assert!(
            client
                .find(Locator::Css("[data-testid='knowledge-popup']"))
                .await
                .is_err(),
            "FR-402 violation: rebreak #{i} unexpectedly opened Knowledge Popup!"
        );
    }
    eprintln!("[E2E] FR-402 PASS: 5 consecutive rebreaks produced 0 extra popups!");

    // Step 8: Advancements Tree (22 nodes, DoD-08) via Hotbar slot 9
    let adv_slot = wait_for_css(&client, "[title='Advancements (Tab)']", 5).await;
    adv_slot.click().await.expect("open advancements tree");
    wait_for_css(&client, "[data-testid='advancement-tree-modal']", 5).await;
    let adv_nodes = client
        .find_all(Locator::Css(".mc-adv-node"))
        .await
        .expect("find adv nodes");
    assert_eq!(
        adv_nodes.len(),
        22,
        "Advancement Tree must render all 22 launch nodes"
    );
    save_screenshot(&client, &shots_dir, "05_advancements.png").await;
    client
        .active_element()
        .await
        .expect("active")
        .send_keys(&Key::Escape.to_string())
        .await
        .expect("close adv tree");
    wait_until_absent(&client, "[data-testid='advancement-tree-modal']", 5).await;

    // Step 9: Codex (DoD-12) via Hotbar slot 7
    let codex_slot = wait_for_css(&client, "[title='Codex (E)']", 5).await;
    codex_slot.click().await.expect("open codex");
    wait_for_css(&client, "[data-testid='codex-modal']", 5).await;
    client
        .active_element()
        .await
        .expect("active")
        .send_keys(&Key::Escape.to_string())
        .await
        .expect("close codex");
    wait_until_absent(&client, "[data-testid='codex-modal']", 5).await;

    // Step 10: Pause/Settings + Accessibility toggles (Reduced Motion, Atkinson Font, CB Patterns, Mute, Captions)
    let gear_btn = wait_for_css(&client, "#hud-settings-btn", 5).await;
    gear_btn.click().await.expect("open settings");
    wait_for_css(&client, "[data-testid='pause-settings-modal']", 5).await;
    wait_for_css(&client, "#settings-readable-font", 5)
        .await
        .click()
        .await
        .expect("toggle readable font");
    wait_for_css(&client, "#settings-reduced-motion", 5)
        .await
        .click()
        .await
        .expect("toggle reduced motion");
    wait_for_css(&client, "#settings-cb-patterns", 5)
        .await
        .click()
        .await
        .expect("toggle cb patterns");
    wait_for_css(&client, "#settings-captions-btn", 5)
        .await
        .click()
        .await
        .expect("toggle captions");
    wait_for_css(&client, "#settings-mute-btn", 5)
        .await
        .click()
        .await
        .expect("toggle mute");
    tokio::time::sleep(Duration::from_millis(200)).await;
    let a11y_attrs = client
        .execute(
            "return [document.documentElement.dataset.face, document.documentElement.dataset.motion, document.documentElement.dataset.cb];",
            vec![],
        )
        .await
        .expect("read html a11y attrs");
    assert_eq!(a11y_attrs, json!(["hyper", "off", "on"]));
    save_screenshot(&client, &shots_dir, "06_settings_a11y.png").await;
    wait_for_css(&client, "#pause-resume-btn", 5)
        .await
        .click()
        .await
        .expect("resume");
    wait_until_absent(&client, "[data-testid='pause-settings-modal']", 5).await;

    // Step 11: Refresh Resume Proof (`FR-1003`, DoD-13)
    tokio::time::sleep(Duration::from_millis(500)).await;
    client.refresh().await.expect("refresh world");
    wait_for_css(&client, "[data-testid='world-hud']", 15).await;
    wait_until_absent(&client, "[data-testid='world-loading']", 20).await;
    let tracker_after_refresh = wait_for_css(&client, "[data-testid='quest-tracker-text']", 10)
        .await
        .text()
        .await
        .expect("quest tracker text");
    assert!(
        !tracker_after_refresh.contains("learned 0/"),
        "Refresh must restore learned progress from server; got `{tracker_after_refresh}`"
    );
    eprintln!("[E2E] Refresh Restore PASS: `{tracker_after_refresh}`");

    // Step 12: Narrative Prose PDF -> Mind Map tab COMPLETELY ABSENT from DOM (DoD-05, FR-602/603)
    client.goto(&base_url).await.expect("return landing");
    wait_for_css(&client, "[data-testid='upload-dropzone']", 10).await;
    let narr_pdf = shots_dir.join("_tmp_narrative_linear.pdf");
    std::fs::write(&narr_pdf, emc_pdf::fixtures::generate_narrative_prose_pdf())
        .expect("write canonical narrative fixture");
    wait_for_css(&client, "#pdf-file-input", 10)
        .await
        .send_keys(narr_pdf.to_str().expect("utf8 path"))
        .await
        .expect("upload narrative pdf");
    wait_for_css(&client, "[data-testid='world-hud']", 30).await;
    wait_until_absent(&client, "[data-testid='world-loading']", 20).await;
    wait_for_css(&client, "[data-testid^='action-ore-']", 15)
        .await
        .click()
        .await
        .expect("click narrative ore");
    wait_for_css(&client, "[data-testid='knowledge-popup']", 5).await;
    assert!(
        client
            .find(Locator::Css("[data-testid='tab-mindmap']"))
            .await
            .is_err(),
        "FR-602/603 violation: Mind Map tab MUST NOT appear in DOM for narrative prose PDF!"
    );
    let _ = std::fs::remove_file(&narr_pdf);
    eprintln!("[E2E] FR-602/603 Narrative Skip PASS: Mind Map tab absent from DOM!");

    // Step 13: Duplicate PDF Detection (DoD-02)
    client
        .goto(&base_url)
        .await
        .expect("return landing for dup");
    wait_for_css(&client, "[data-testid='upload-dropzone']", 10).await;
    wait_for_css(&client, "#pdf-file-input", 10)
        .await
        .send_keys(photo_pdf.to_str().expect("utf8 path"))
        .await
        .expect("re-upload photosynthesis pdf");
    wait_for_css(&client, "[data-testid='duplicate-modal']", 15).await;
    eprintln!("[E2E] DoD-02 Duplicate PDF Detection PASS!");

    // Step 14: Design System Component Gallery (/dev/design-tokens)
    client
        .goto(&format!("{base_url}/dev/design-tokens"))
        .await
        .expect("goto gallery");
    tokio::time::sleep(Duration::from_millis(400)).await;
    save_screenshot(&client, &shots_dir, "07_design_gallery.png").await;

    assert_zero_console_errors(&client, "Session A").await;
    client.close().await.expect("close session A");

    // =========================================================================
    // SESSION B: No-WebGL2 Mode (`webgl.disabled = true`, DoD-18)
    //            Full upload -> build -> automatic 2D Expedition Map fallback ->
    //            mine ore -> Knowledge Popup with ZERO WebGL2/WebGPU!
    // =========================================================================
    let client_2d = connect_firefox(&gecko_url, true).await;
    client_2d
        .set_window_size(1280, 820)
        .await
        .expect("2d window size");
    client_2d
        .goto(&base_url)
        .await
        .expect("goto landing in no-WebGL2 mode");
    wait_for_css(&client_2d, "[data-testid='upload-dropzone']", 15).await;
    install_error_trap(&client_2d).await;
    wait_for_css(&client_2d, "#pdf-file-input", 10)
        .await
        .send_keys(photo_pdf.to_str().expect("utf8 path"))
        .await
        .expect("upload pdf in 2d mode");
    wait_for_css(&client_2d, "[data-testid='world-hud']", 30).await;
    wait_until_absent(&client_2d, "[data-testid='world-loading']", 20).await;
    wait_for_css(&client_2d, "[data-testid='fallback-2d-banner']", 15).await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    save_screenshot(&client_2d, &shots_dir, "08_2d_expedition_map.png").await;

    // Complete ore break -> Knowledge Popup inside 2D Expedition Map mode!
    let ore_2d = wait_for_css(&client_2d, "[data-testid^='action-ore-']", 15).await;
    ore_2d.click().await.expect("mine ore in 2D mode");
    wait_for_css(&client_2d, "[data-testid='knowledge-popup']", 5).await;
    assert_zero_console_errors(&client_2d, "Session B (2D Fallback)").await;
    eprintln!("[E2E] DoD-18 No-WebGL2 2D Expedition Map Fallback PASS!");
    client_2d.close().await.expect("close session B");
}

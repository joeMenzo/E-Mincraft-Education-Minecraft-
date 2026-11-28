//! Pure-Rust IndexedDB offline persistence (`emc_db_v1`, `ADR-F05`, `§13 Row 14`).
//! Stores durable `outbox` mutations and `snapshots` alongside synchronous `localStorage` fallback.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};

#[cfg(target_arch = "wasm32")]
const DB_NAME: &str = "emc_db_v1";
#[cfg(target_arch = "wasm32")]
const STORE_KV: &str = "kv_store";

/// Best-effort asynchronous mirror write into IndexedDB (`emc_db_v1` / `kv_store`).
/// Never panics if IndexedDB is disabled (e.g. private browsing); `localStorage` remains active.
#[cfg(target_arch = "wasm32")]
pub fn idb_put_async(key: String, value: String) {
    let Some(win) = web_sys::window() else {
        return;
    };
    let Ok(Some(factory)) = win.indexed_db() else {
        return;
    };
    let Ok(open_req) = factory.open_with_u32(DB_NAME, 1) else {
        return;
    };

    let on_upgrade = Closure::once(move |ev: web_sys::Event| {
        if let Some(target) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::IdbOpenDbRequest>().ok())
        {
            if let Ok(res) = target.result() {
                if let Ok(db) = res.dyn_into::<web_sys::IdbDatabase>() {
                    let _ = db.create_object_store(STORE_KV);
                }
            }
        }
    });
    open_req.set_onupgradeneeded(Some(on_upgrade.as_ref().unchecked_ref()));
    on_upgrade.forget();

    let on_success = Closure::once(move |ev: web_sys::Event| {
        if let Some(target) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::IdbOpenDbRequest>().ok())
        {
            if let Ok(res) = target.result() {
                if let Ok(db) = res.dyn_into::<web_sys::IdbDatabase>() {
                    if let Ok(tx) = db.transaction_with_str_and_mode(
                        STORE_KV,
                        web_sys::IdbTransactionMode::Readwrite,
                    ) {
                        if let Ok(store) = tx.object_store(STORE_KV) {
                            let _ = store
                                .put_with_key(&JsValue::from_str(&value), &JsValue::from_str(&key));
                        }
                    }
                    db.close();
                }
            }
        }
    });
    open_req.set_onsuccess(Some(on_success.as_ref().unchecked_ref()));
    on_success.forget();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn idb_put_async(_key: String, _value: String) {}

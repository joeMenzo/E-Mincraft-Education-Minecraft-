//! Dedicated WASM Web Worker performing off-thread greedy chunk meshing (`ADR-F02`).
//! Receives `[cx: i32, cz: i32, generation: u32, gold_border: u8, slab: Uint8Array(20736)]`
//! and posts back zero-copy transferable vertex/index buffers.

fn main() {
    #[cfg(target_arch = "wasm32")]
    {
        console_error_panic_hook::set_once();
        run_worker_loop();
    }
}

#[cfg(target_arch = "wasm32")]
fn run_worker_loop() {
    use emc_engine::mesher::greedy_mesh_halo_slab;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let Ok(scope) = js_sys::global().dyn_into::<web_sys::DedicatedWorkerGlobalScope>() else {
        return;
    };
    let scope_clone = scope.clone();

    let on_msg =
        Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev: web_sys::MessageEvent| {
            let data = ev.data();
            let cx = js_sys::Reflect::get(&data, &"cx".into())
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i32;
            let cz = js_sys::Reflect::get(&data, &"cz".into())
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i32;
            let generation = js_sys::Reflect::get(&data, &"generation".into())
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as u32;
            let gold_border = js_sys::Reflect::get(&data, &"gold_border".into())
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let Ok(slab_val) = js_sys::Reflect::get(&data, &"slab".into()) else {
                return;
            };
            let Ok(slab_arr) = slab_val.dyn_into::<js_sys::Uint8Array>() else {
                return;
            };
            let slab = slab_arr.to_vec();
            let mesh = greedy_mesh_halo_slab(cx, cz, generation, &slab, gold_border);

            let ov = js_sys::Uint8Array::from(bytemuck::cast_slice::<_, u8>(&mesh.opaque_vertices));
            let oi = js_sys::Uint32Array::from(mesh.opaque_indices.as_slice());
            let cv = js_sys::Uint8Array::from(bytemuck::cast_slice::<_, u8>(&mesh.cutout_vertices));
            let ci = js_sys::Uint32Array::from(mesh.cutout_indices.as_slice());

            let resp = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&resp, &"cx".into(), &cx.into());
            let _ = js_sys::Reflect::set(&resp, &"cz".into(), &cz.into());
            let _ = js_sys::Reflect::set(&resp, &"generation".into(), &generation.into());
            let _ = js_sys::Reflect::set(&resp, &"opaque_vertices".into(), &ov);
            let _ = js_sys::Reflect::set(&resp, &"opaque_indices".into(), &oi);
            let _ = js_sys::Reflect::set(&resp, &"cutout_vertices".into(), &cv);
            let _ = js_sys::Reflect::set(&resp, &"cutout_indices".into(), &ci);

            let transfer = js_sys::Array::new();
            transfer.push(&ov.buffer());
            transfer.push(&oi.buffer());
            transfer.push(&cv.buffer());
            transfer.push(&ci.buffer());

            let _ = scope_clone.post_message_with_transfer(&resp, &transfer);
        });

    scope.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
    on_msg.forget();
}

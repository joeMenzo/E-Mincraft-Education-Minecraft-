fn main() {
    #[cfg(target_arch = "wasm32")]
    {
        console_error_panic_hook::set_once();
        if let Some(splash) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("emc-boot-splash"))
        {
            splash.remove();
        }
        leptos::mount::mount_to_body(emc_client::App);
    }
}

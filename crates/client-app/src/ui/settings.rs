//! Pause & Settings Menu (`Esc`, `FR-1101`, `FR-1102`, `FR-306`, `FR-303`, `FR-1001`, `FR-107`).

use crate::gameplay::KeyAction;
use crate::state::{write_storage, AuthStore, ThemeStore, WorldSessionStore};
use crate::ui::focus::{focus_first_in_container, trap_tab_in_container};
use crate::ui::primitives::{
    McButton, McButtonVariant, McChip, McDirtHeader, McPanel, McSign, McSilverPanel,
};
use emc_core::{AuthMergeRequest, DifficultyMode, GameplayEventType, PatchWorldRequest};
use emc_engine::{GraphicsPreset, TextureLayer, ThemePalette};
use leptos::prelude::*;
use leptos_router::components::A;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn PauseSettingsModal(
    #[prop(into)] on_resume: Callback<()>,
    #[prop(into)] on_settings_changed: Callback<()>,
    #[prop(into, optional)] on_theme_reloaded: Option<Callback<emc_core::WorldTheme>>,
) -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let theme_store = expect_context::<ThemeStore>();
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let remapping = RwSignal::new(Option::<KeyAction>::None);
    let merge_email = RwSignal::new(String::new());
    let merge_pw = RwSignal::new(String::new());
    let status_note = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
        if session.pause_open.get() {
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        }
    });

    let close = Callback::new(move |()| {
        remapping.set(None);
        session.pause_open.set(false);
        on_resume.run(());
    });

    view! {
        {move || {
            if !session.pause_open.get() {
                return None;
            }
            let cur = session.settings.get();
            let free_roam = session.progress.get().map(|p| p.free_roam).unwrap_or(false);
            let wid = session.world_id.get();
            let doc_id = session.manifest.get().map(|m| m.document_id).unwrap_or_default();
            let seed_display = session
                .manifest
                .get()
                .map(|m| m.seed_display.unwrap_or_else(|| m.seed.to_uppercase()))
                .unwrap_or_else(|| "9F27C0DE".to_string());

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-pause-title"
                    data-testid="pause-settings-modal"
                    node_ref=modal_ref
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if let Some(action) = remapping.get_untracked() {
                            ev.prevent_default();
                            if ev.key() != "Escape" {
                                let code = ev.code();
                                session.settings.update(|s| {
                                    s.keymap.set_binding(action, code);
                                    if let Ok(raw) = serde_json::to_string(&s.keymap) {
                                        write_storage("emc_keymap_v1", &raw);
                                    }
                                });
                            }
                            remapping.set(None);
                            return;
                        }
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            close.run(());
                        } else if let Some(el) = modal_ref.get() {
                            trap_tab_in_container(&ev, el.as_ref());
                        }
                    }
                >
                    <McSilverPanel style="width:min(760px,94vw);max-height:88vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(|| "Game Paused · Settings".to_string())
                            title_id="emc-pause-title"
                            icon=TextureLayer::Stone
                            bob_icon=false
                            on_close=close
                        />

                        <div class="mc-popup__body" style="display:flex;flex-direction:column;gap:14px;">
                            <div style="display:flex;flex-wrap:wrap;gap:8px;">
                                <McButton
                                    variant=McButtonVariant::Xp
                                    id="pause-resume-btn"
                                    on_click=Callback::new(move |_| close.run(()))
                                >"▶ Back to World"</McButton>
                                <A href="/library" attr:class="mc-btn">"📚 World Library"</A>
                                <A href="/" attr:class="mc-btn">"⬆ Upload New PDF"</A>
                                <McChip tone="gold">{format!("Seed: {seed_display}")}</McChip>
                            </div>

                            {move || status_note.get().map(|n| view! {
                                <McSign title="Notice">{n}</McSign>
                            })}

                            // Audio Controls (FR-1101, §10.8)
                            <McPanel dark=true style="padding:12px;">
                                <h3 class="mc-px" style="margin:0 0 10px;color:var(--gold);">"AUDIO & CAPTIONS"</h3>
                                <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:10px;align-items:center;">
                                    <McButton
                                        id="settings-mute-btn"
                                        on_click=Callback::new(move |_| session.toggle_mute())
                                    >
                                        {if cur.muted { "🔇 Sound: MUTED" } else { "🔊 Sound: ON" }}
                                    </McButton>
                                    <McButton
                                        id="settings-captions-btn"
                                        on_click=Callback::new(move |_| {
                                            session.settings.update(|s| {
                                                s.captions_mode = !s.captions_mode;
                                                write_storage("emc_captions_v1", if s.captions_mode { "true" } else { "false" });
                                            });
                                        })
                                    >
                                        {if cur.captions_mode { "Captions: ON ✓" } else { "Captions: OFF" }}
                                    </McButton>
                                    <label>
                                        <span>{format!("Master: {:.0}%", cur.master_vol * 100.0)}</span>
                                        <input
                                            type="range"
                                            class="mc-range"
                                            min="0"
                                            max="100"
                                            step="5"
                                            prop:value=move || (session.settings.get().master_vol * 100.0).round().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                                    let s = session.settings.get_untracked();
                                                    session.update_volumes(v / 100.0, s.sfx_vol, s.ambience_vol);
                                                }
                                            }
                                        />
                                    </label>
                                    <label>
                                        <span>{format!("SFX: {:.0}%", cur.sfx_vol * 100.0)}</span>
                                        <input
                                            type="range"
                                            class="mc-range"
                                            min="0"
                                            max="100"
                                            step="5"
                                            prop:value=move || (session.settings.get().sfx_vol * 100.0).round().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                                    let s = session.settings.get_untracked();
                                                    session.update_volumes(s.master_vol, v / 100.0, s.ambience_vol);
                                                }
                                            }
                                        />
                                    </label>
                                </div>
                            </McPanel>

                            // Accessibility (FR-1102/1103)
                            <McPanel dark=true style="padding:12px;">
                                <h3 class="mc-px" style="margin:0 0 10px;color:var(--gold);">"ACCESSIBILITY (WCAG 2.1 AA)"</h3>
                                <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:10px;align-items:center;">
                                    <McButton
                                        id="settings-readable-font"
                                        on_click=Callback::new(move |_| theme_store.readable_font.update(|v| *v = !*v))
                                    >
                                        {move || if theme_store.readable_font.get() { "Font: Atkinson ✓" } else { "Font: Silkscreen" }}
                                    </McButton>
                                    <McButton
                                        id="settings-reduced-motion"
                                        on_click=Callback::new(move |_| {
                                            theme_store.reduced_motion.update(|v| *v = !*v);
                                            on_settings_changed.run(());
                                        })
                                    >
                                        {move || if theme_store.reduced_motion.get() { "Reduced Motion: ON" } else { "Reduced Motion: OFF" }}
                                    </McButton>
                                    <McButton
                                        id="settings-cb-patterns"
                                        variant=McButtonVariant::Amethyst
                                        on_click=Callback::new(move |_| {
                                            theme_store.colorblind_patterns.update(|v| *v = !*v);
                                            on_settings_changed.run(());
                                        })
                                    >
                                        {move || if theme_store.colorblind_patterns.get() { "CB Patterns: ON ✓" } else { "CB Patterns: OFF" }}
                                    </McButton>
                                    <label>
                                        <span>{move || format!("UI Scale: {}%", theme_store.ui_scale_pct.get())}</span>
                                        <input
                                            type="range"
                                            class="mc-range"
                                            min="100"
                                            max="150"
                                            step="10"
                                            prop:value=move || theme_store.ui_scale_pct.get().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<u16>() {
                                                    theme_store.ui_scale_pct.set(v.clamp(100, 150));
                                                }
                                            }
                                        />
                                    </label>
                                </div>
                            </McPanel>

                            // Gameplay, Graphics, Free Roam & World Controls (FR-306, FR-1101)
                            <McPanel dark=true style="padding:12px;">
                                <h3 class="mc-px" style="margin:0 0 10px;color:var(--gold);">"WORLD, GRAPHICS & FREE ROAM"</h3>
                                <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:10px;align-items:end;">
                                    <McButton
                                        id="settings-free-roam"
                                        variant=if free_roam { McButtonVariant::Xp } else { McButtonVariant::Amethyst }
                                        on_click=Callback::new(move |_| {
                                            let next = !free_roam;
                                            session.progress.update(|opt| {
                                                if let Some(p) = opt {
                                                    p.free_roam = next;
                                                }
                                            });
                                            let mut ev = session.make_event(GameplayEventType::FreeRoamToggled);
                                            ev.value = Some(next);
                                            session.queue_event(ev, 0);
                                            let api = auth.api_client();
                                            spawn_local(async move {
                                                session.flush_sync(&api, None, None).await;
                                            });
                                            on_settings_changed.run(());
                                        })
                                    >
                                        {if free_roam { "Free Roam: ON ✓" } else { "Free Roam: OFF" }}
                                    </McButton>

                                    <McButton
                                        id="settings-2d-toggle"
                                        on_click=Callback::new(move |_| {
                                            session.settings.update(|s| {
                                                s.force_2d = !s.force_2d;
                                                write_storage("emc_force_2d_v1", if s.force_2d { "true" } else { "false" });
                                            });
                                            status_note.set(Some("Renderer preference saved — reload world to switch 3D/2D.".to_string()));
                                        })
                                    >
                                        {if cur.force_2d { "Renderer: 2D Map" } else { "Renderer: Auto 3D" }}
                                    </McButton>

                                    <label>
                                        <span>"Graphics Preset"</span>
                                        <select
                                            class="mc-select"
                                            on:change=move |ev| {
                                                let p = GraphicsPreset::from_str_lossy(&event_target_value(&ev));
                                                session.settings.update(|s| {
                                                    s.graphics_preset = p;
                                                    s.view_distance = p.view_distance_chunks();
                                                });
                                                on_settings_changed.run(());
                                            }
                                        >
                                            <option value="fast" selected=cur.graphics_preset == GraphicsPreset::Fast>"Fast"</option>
                                            <option value="fancy" selected=cur.graphics_preset == GraphicsPreset::Fancy>"Fancy"</option>
                                            <option value="fabulous" selected=cur.graphics_preset == GraphicsPreset::Fabulous>"Fabulous"</option>
                                            <option value="lite" selected=cur.graphics_preset == GraphicsPreset::Lite>"Explorer Lite"</option>
                                        </select>
                                    </label>

                                    <label>
                                        <span>{format!("FOV: {:.0}°", cur.fov_deg)}</span>
                                        <input
                                            type="range"
                                            class="mc-range"
                                            min="60"
                                            max="100"
                                            prop:value=move || session.settings.get().fov_deg.round().to_string()
                                            on:input=move |ev| {
                                                if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                                                    session.settings.update(|s| s.fov_deg = v.clamp(60.0, 100.0));
                                                    on_settings_changed.run(());
                                                }
                                            }
                                        />
                                    </label>

                                    <label>
                                        <span>"World Theme"</span>
                                        <select
                                            class="mc-select"
                                            on:change=move |ev| {
                                                let th = ThemePalette::parse_theme_str(&event_target_value(&ev));
                                                theme_store.theme.set(th);
                                                let wid2 = wid.clone();
                                                let cb = on_theme_reloaded;
                                                spawn_local(async move {
                                                    let api = auth.api_client();
                                                    let _ = api.patch_world(&wid2, &PatchWorldRequest {
                                                        title: None,
                                                        theme: Some(th),
                                                        reroll_decoration: None,
                                                    }).await;
                                                    if let Some(reload) = cb {
                                                        reload.run(th);
                                                    }
                                                });
                                                on_settings_changed.run(());
                                            }
                                        >
                                            {ThemePalette::ALL.iter().map(|p| {
                                                let attr = p.data_theme_attr;
                                                view! {
                                                    <option value=attr selected=move || theme_store.theme.get().as_str() == attr>
                                                        {p.label}
                                                    </option>
                                                }
                                            }).collect::<Vec<_>>()}
                                        </select>
                                    </label>

                                    <label>
                                        <span>"Difficulty (P1)"</span>
                                        <select
                                            class="mc-select"
                                            on:change=move |ev| {
                                                let d = match event_target_value(&ev).as_str() {
                                                    "apprentice" => DifficultyMode::Apprentice,
                                                    "expert" => DifficultyMode::Expert,
                                                    _ => DifficultyMode::Scholar,
                                                };
                                                session.settings.update(|s| s.difficulty = d);
                                            }
                                        >
                                            <option value="apprentice" selected=cur.difficulty == DifficultyMode::Apprentice>"Apprentice"</option>
                                            <option value="scholar" selected=cur.difficulty == DifficultyMode::Scholar>"Scholar"</option>
                                            <option value="expert" selected=cur.difficulty == DifficultyMode::Expert>"Expert"</option>
                                        </select>
                                    </label>
                                </div>
                            </McPanel>

                            // Key Remapping UI (FR-401)
                            <McPanel dark=true style="padding:12px;">
                                <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
                                    <h3 class="mc-px" style="margin:0;color:var(--gold);">"KEY BINDINGS (REMAPPABLE)"</h3>
                                    <McButton on_click=Callback::new(move |_| {
                                        session.settings.update(|s| s.keymap = Default::default());
                                        write_storage("emc_keymap_v1", "");
                                    })>"Reset Defaults"</McButton>
                                </div>
                                <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:6px;">
                                    {KeyAction::ALL.into_iter().map(|act| {
                                        let key_str = cur.keymap.binding_for(act).to_string();
                                        let is_waiting = remapping.get() == Some(act);
                                        view! {
                                            <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;padding:6px 8px;background:var(--surface);box-shadow:0 0 0 2px #000;">
                                                <span style="font-size:13px;">{act.label()}</span>
                                                <McButton
                                                    variant=if is_waiting { McButtonVariant::Gold } else { McButtonVariant::Stone }
                                                    on_click=Callback::new(move |_| remapping.set(Some(act)))
                                                >
                                                    {if is_waiting { "Press key…".to_string() } else { key_str.clone() }}
                                                </McButton>
                                            </div>
                                        }
                                    }).collect::<Vec<_>>()}
                                </div>
                            </McPanel>

                            // Account Merge (FR-1001) & Privacy Source Delete (FR-107)
                            <McPanel dark=true style="padding:12px;">
                                <h3 class="mc-px" style="margin:0 0 10px;color:var(--gold);">"ACCOUNT & PRIVACY"</h3>
                                <div style="display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin-bottom:10px;">
                                    <input
                                        type="email"
                                        class="mc-input"
                                        style="flex:1 1 180px;"
                                        placeholder="Email to upgrade guest session"
                                        prop:value=move || merge_email.get()
                                        on:input=move |ev| merge_email.set(event_target_value(&ev))
                                    />
                                    <input
                                        type="password"
                                        class="mc-input"
                                        style="flex:1 1 160px;"
                                        placeholder="Password (10+ chars)"
                                        prop:value=move || merge_pw.get()
                                        on:input=move |ev| merge_pw.set(event_target_value(&ev))
                                    />
                                    <McButton
                                        variant=McButtonVariant::Xp
                                        on_click=Callback::new(move |_| {
                                            let email = merge_email.get_untracked();
                                            let pw = merge_pw.get_untracked();
                                            if email.is_empty() || pw.len() < 10 {
                                                status_note.set(Some("Enter a valid email and 10+ character password.".to_string()));
                                                return;
                                            }
                                            spawn_local(async move {
                                                let api = auth.api_client();
                                                match api.auth_merge(&AuthMergeRequest {
                                                    method: "email".to_string(),
                                                    email: Some(email),
                                                    password: Some(pw),
                                                    oauth_code: None,
                                                    age_bracket: Some("adult".to_string()),
                                                    guardian_consent_token: None,
                                                }).await {
                                                    Ok(tok) => {
                                                        auth.set_token(tok);
                                                        status_note.set(Some("Guest progress merged into your account!".to_string()));
                                                    }
                                                    Err(err) => status_note.set(Some(err.to_sign_envelope().error.sign_body)),
                                                }
                                            });
                                        })
                                    >"Upgrade Guest"</McButton>
                                </div>
                                <div style="display:flex;flex-wrap:wrap;gap:8px;">
                                    <McButton
                                        variant=McButtonVariant::Danger
                                        on_click=Callback::new(move |_| {
                                            let d = doc_id.clone();
                                            if d.is_empty() {
                                                return;
                                            }
                                            spawn_local(async move {
                                                let api = auth.api_client();
                                                if api.delete_document(&d, false).await.is_ok() {
                                                    status_note.set(Some("Source PDF deleted — your study world remains intact (FR-107).".to_string()));
                                                }
                                            });
                                        })
                                    >"Delete Source PDF (Keep World)"</McButton>
                                </div>
                            </McPanel>
                        </div>
                    </McSilverPanel>
                </div>
            })
        }}
    }
}

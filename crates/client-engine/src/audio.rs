//! Pure-Rust WebAudio synthesis graph (`PRD §10.8`, `docs/ASSET-MANIFEST.md` §3, `DoD-16`).
//! 100% original procedural synthesis — zero Mojang audio assets.
//! Default: Sound ON at 60% master volume; instant master mute (`set_value_at_time(0.0, now)`).

use emc_core::WorldTheme;
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMaterial {
    Dirt,
    Wood,
    Stone,
    Crystal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundCue {
    UiClick,
    BlockBreak(BlockMaterial),
    OreReveal,
    PopupOpen,
    /// Original rising A-major 3-note triad (E5 -> A5 -> C#6) — explicitly NOT Minecraft's chime.
    Advancement {
        name: String,
    },
    QuizCorrect,
    QuizWrong,
    RuneDoorDissolve,
    GuardianFireworks,
    CozyRespawn,
    ItemPickup,
    CraftSuccess,
}

impl SoundCue {
    /// Caption text emitted when Captions Mode is enabled (`FR-1102`, `DoD-16`).
    pub fn caption_text(&self) -> Option<String> {
        match self {
            Self::UiClick => None,
            Self::BlockBreak(BlockMaterial::Crystal) => {
                Some("[Insight Crystal shattered!]".to_string())
            }
            Self::BlockBreak(_) => Some("[Block broken]".to_string()),
            Self::OreReveal => Some("[Knowledge Ore revealed!]".to_string()),
            Self::PopupOpen => Some("[Knowledge Popup opened]".to_string()),
            Self::Advancement { name } => Some(format!("[★ Advancement made: {name}]")),
            Self::QuizCorrect => Some("[✓ Correct! +5 XP]".to_string()),
            Self::QuizWrong => Some("[Try again — hint shown]".to_string()),
            Self::RuneDoorDissolve => Some("[Region gate unlocked!]".to_string()),
            Self::GuardianFireworks => Some("[🎆 World Mastered!]".to_string()),
            Self::CozyRespawn => Some("[Returned safely to Beacon!]".to_string()),
            Self::ItemPickup => Some("[Item picked up]".to_string()),
            Self::CraftSuccess => Some("[Item crafted!]".to_string()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioSettings {
    pub muted: bool,
    /// `0.0..=1.0`, default `0.60` per PRD §10.3 / §10.8.
    pub master_volume: f32,
    pub sfx_volume: f32,
    pub ambience_volume: f32,
    pub popup_ducked: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            muted: false,
            master_volume: 0.60,
            sfx_volume: 1.0,
            ambience_volume: 0.70,
            popup_ducked: false,
        }
    }
}

impl AudioSettings {
    pub fn effective_master_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.master_volume.clamp(0.0, 1.0) * 0.55
        }
    }

    pub fn effective_duck_gain(&self) -> f32 {
        if self.popup_ducked {
            0.50 // ~ -6 dB when popup open
        } else {
            1.0
        }
    }
}

/// Global pure-Rust WebAudio engine singleton for WASM UI + 3D/2D engine events.
pub struct AudioEngine {
    settings: AudioSettings,
    rng: ChaCha20Rng,
    active_theme: WorldTheme,
    #[cfg(target_arch = "wasm32")]
    ctx: Option<web_sys::AudioContext>,
    #[cfg(target_arch = "wasm32")]
    master_gain: Option<web_sys::GainNode>,
    #[cfg(target_arch = "wasm32")]
    sfx_gain: Option<web_sys::GainNode>,
    #[cfg(target_arch = "wasm32")]
    ambience_gain: Option<web_sys::GainNode>,
    #[cfg(target_arch = "wasm32")]
    duck_gain: Option<web_sys::GainNode>,
    #[cfg(target_arch = "wasm32")]
    ambience_started: bool,
    #[cfg(target_arch = "wasm32")]
    ambience_filter: Option<web_sys::BiquadFilterNode>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            settings: AudioSettings::default(),
            rng: ChaCha20Rng::seed_from_u64(0x9F27_C0DE),
            active_theme: WorldTheme::ClassicOverworld,
            #[cfg(target_arch = "wasm32")]
            ctx: None,
            #[cfg(target_arch = "wasm32")]
            master_gain: None,
            #[cfg(target_arch = "wasm32")]
            sfx_gain: None,
            #[cfg(target_arch = "wasm32")]
            ambience_gain: None,
            #[cfg(target_arch = "wasm32")]
            duck_gain: None,
            #[cfg(target_arch = "wasm32")]
            ambience_started: false,
            #[cfg(target_arch = "wasm32")]
            ambience_filter: None,
        }
    }

    pub fn settings(&self) -> AudioSettings {
        self.settings
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.settings.muted = muted;
        self.sync_gains();
    }

    pub fn set_volumes(&mut self, master: f32, sfx: f32, ambience: f32) {
        self.settings.master_volume = master.clamp(0.0, 1.0);
        self.settings.sfx_volume = sfx.clamp(0.0, 1.0);
        self.settings.ambience_volume = ambience.clamp(0.0, 1.0);
        self.sync_gains();
    }

    pub fn set_popup_ducked(&mut self, ducked: bool) {
        self.settings.popup_ducked = ducked;
        self.sync_gains();
    }

    pub fn set_biome_theme(&mut self, theme: WorldTheme) {
        self.active_theme = theme;
        #[cfg(target_arch = "wasm32")]
        if let (Some(ctx), Some(flt)) = (&self.ctx, &self.ambience_filter) {
            let freq = biome_filter_freq(theme);
            let _ = flt.frequency().set_value_at_time(freq, ctx.current_time());
        }
    }

    pub fn sync_gains(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(ctx) = &self.ctx {
            let now = ctx.current_time();
            if let Some(m) = &self.master_gain {
                let _ = m
                    .gain()
                    .set_value_at_time(self.settings.effective_master_gain(), now);
            }
            if let Some(s) = &self.sfx_gain {
                let _ = s.gain().set_value_at_time(self.settings.sfx_volume, now);
            }
            if let Some(a) = &self.ambience_gain {
                // -18 LUFS soft background floor (~0.09 linear gain into master)
                let _ = a
                    .gain()
                    .set_value_at_time(self.settings.ambience_volume * 0.09, now);
            }
            if let Some(d) = &self.duck_gain {
                let _ = d
                    .gain()
                    .set_value_at_time(self.settings.effective_duck_gain(), now);
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn ensure_context(&mut self) -> bool {
        if self.ctx.is_none() {
            let Ok(ctx) = web_sys::AudioContext::new() else {
                return false;
            };
            let Ok(master) = ctx.create_gain() else {
                return false;
            };
            let Ok(duck) = ctx.create_gain() else {
                return false;
            };
            let Ok(sfx) = ctx.create_gain() else {
                return false;
            };
            let Ok(amb) = ctx.create_gain() else {
                return false;
            };

            let _ = sfx.connect_with_audio_node(&duck);
            let _ = amb.connect_with_audio_node(&duck);
            let _ = duck.connect_with_audio_node(&master);
            let _ = master.connect_with_audio_node(&ctx.destination());

            self.ctx = Some(ctx);
            self.master_gain = Some(master);
            self.duck_gain = Some(duck);
            self.sfx_gain = Some(sfx);
            self.ambience_gain = Some(amb);
            self.sync_gains();
        }
        if let Some(ctx) = &self.ctx {
            if ctx.state() == web_sys::AudioContextState::Suspended {
                let _ = ctx.resume();
            }
        }
        true
    }

    /// Starts gentle continuous biome ambience loop (`-18 LUFS`, filtered brown/pink noise).
    pub fn ensure_biome_ambience(&mut self, theme: WorldTheme) {
        self.active_theme = theme;
        #[cfg(target_arch = "wasm32")]
        {
            if self.ambience_started || self.settings.muted {
                return;
            }
            if !self.ensure_context() {
                return;
            }
            let (Some(ctx), Some(amb)) = (&self.ctx, &self.ambience_gain) else {
                return;
            };
            let sr = ctx.sample_rate().max(22050.0);
            let len = (sr * 4.0) as u32;
            if let Ok(buf) = ctx.create_buffer(1, len, sr) {
                let mut data = vec![0.0f32; len as usize];
                let mut acc = 0.0f32;
                for sample in &mut data {
                    let white = ((self.rng.next_u32() as f32) / (u32::MAX as f32)) * 2.0 - 1.0;
                    acc = (acc + 0.03 * white).clamp(-1.0, 1.0);
                    *sample = acc * 0.45;
                }
                let _ = buf.copy_to_channel(&data, 0);
                if let (Ok(src), Ok(flt)) = (ctx.create_buffer_source(), ctx.create_biquad_filter())
                {
                    src.set_buffer(Some(&buf));
                    src.set_loop(true);
                    flt.set_type(web_sys::BiquadFilterType::Lowpass);
                    let _ = flt
                        .frequency()
                        .set_value_at_time(biome_filter_freq(theme), ctx.current_time());
                    let _ = src.connect_with_audio_node(&flt);
                    let _ = flt.connect_with_audio_node(amb);
                    let _ = src.start();
                    self.ambience_filter = Some(flt);
                    self.ambience_started = true;
                }
            }
        }
    }

    /// Plays a procedural sound cue and returns any associated caption string (`FR-1102`).
    pub fn play(&mut self, cue: &SoundCue) -> Option<String> {
        let caption = cue.caption_text();
        if self.settings.muted {
            return caption;
        }

        #[cfg(target_arch = "wasm32")]
        {
            if !self.ensure_context() {
                return caption;
            }
            let jitter = 0.92 + ((self.rng.next_u32() as f32) / (u32::MAX as f32)) * 0.16;
            match cue {
                SoundCue::UiClick => {
                    self.play_tone(520.0, 0.05, web_sys::OscillatorType::Square, 0.10, 0.0);
                }
                SoundCue::BlockBreak(mat) => {
                    let (cutoff, thump) = match mat {
                        BlockMaterial::Dirt => (700.0, 130.0),
                        BlockMaterial::Wood => (950.0, 155.0),
                        BlockMaterial::Stone => (1150.0, 165.0),
                        BlockMaterial::Crystal => (2200.0, 190.0),
                    };
                    self.play_noise(0.18, 0.24, cutoff * jitter);
                    self.play_tone(
                        thump * jitter,
                        0.09,
                        web_sys::OscillatorType::Triangle,
                        0.10,
                        0.0,
                    );
                }
                SoundCue::OreReveal => {
                    self.play_noise(0.12, 0.16, 1600.0);
                    self.play_tone(659.25, 0.10, web_sys::OscillatorType::Triangle, 0.14, 0.0);
                    self.play_tone(987.77, 0.16, web_sys::OscillatorType::Triangle, 0.12, 0.06);
                }
                SoundCue::PopupOpen => {
                    self.play_tone(440.0, 0.07, web_sys::OscillatorType::Triangle, 0.12, 0.0);
                    self.play_tone(720.0, 0.09, web_sys::OscillatorType::Triangle, 0.10, 0.04);
                }
                SoundCue::Advancement { .. } => {
                    // Original 3-note rising A-major triad (E5 -> A5 -> C#6)
                    self.play_tone(659.25, 0.16, web_sys::OscillatorType::Triangle, 0.16, 0.0);
                    self.play_tone(880.00, 0.16, web_sys::OscillatorType::Triangle, 0.16, 0.11);
                    self.play_tone(1108.73, 0.30, web_sys::OscillatorType::Triangle, 0.16, 0.22);
                }
                SoundCue::QuizCorrect => {
                    self.play_tone(880.0, 0.10, web_sys::OscillatorType::Sine, 0.16, 0.0);
                    self.play_tone(1318.5, 0.18, web_sys::OscillatorType::Sine, 0.13, 0.07);
                }
                SoundCue::QuizWrong => {
                    self.play_tone(180.0, 0.16, web_sys::OscillatorType::Sine, 0.16, 0.0);
                    self.play_noise(0.10, 0.10, 500.0);
                }
                SoundCue::RuneDoorDissolve => {
                    self.play_noise(0.45, 0.18, 1200.0);
                    self.play_tone(440.0, 0.30, web_sys::OscillatorType::Triangle, 0.12, 0.0);
                    self.play_tone(659.25, 0.35, web_sys::OscillatorType::Triangle, 0.12, 0.08);
                }
                SoundCue::GuardianFireworks => {
                    self.play_noise(0.35, 0.24, 3000.0);
                    self.play_tone(523.25, 0.16, web_sys::OscillatorType::Sine, 0.14, 0.04);
                    self.play_tone(659.25, 0.16, web_sys::OscillatorType::Sine, 0.14, 0.14);
                    self.play_tone(783.99, 0.18, web_sys::OscillatorType::Sine, 0.14, 0.24);
                    self.play_tone(1046.50, 0.32, web_sys::OscillatorType::Sine, 0.16, 0.34);
                }
                SoundCue::CozyRespawn => {
                    self.play_tone(523.25, 0.14, web_sys::OscillatorType::Sine, 0.12, 0.0);
                    self.play_tone(659.25, 0.20, web_sys::OscillatorType::Sine, 0.10, 0.09);
                }
                SoundCue::ItemPickup => {
                    self.play_tone(
                        660.0 * jitter,
                        0.055,
                        web_sys::OscillatorType::Sine,
                        0.13,
                        0.0,
                    );
                    self.play_tone(
                        990.0 * jitter,
                        0.075,
                        web_sys::OscillatorType::Sine,
                        0.12,
                        0.04,
                    );
                }
                SoundCue::CraftSuccess => {
                    self.play_tone(523.25, 0.08, web_sys::OscillatorType::Triangle, 0.13, 0.0);
                    self.play_tone(659.25, 0.08, web_sys::OscillatorType::Triangle, 0.13, 0.06);
                    self.play_tone(783.99, 0.14, web_sys::OscillatorType::Triangle, 0.14, 0.12);
                }
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.rng.next_u32();
        }

        caption
    }

    #[cfg(target_arch = "wasm32")]
    fn play_tone(
        &self,
        freq: f32,
        dur_secs: f64,
        osc_type: web_sys::OscillatorType,
        peak_gain: f32,
        delay_secs: f64,
    ) {
        let (Some(ctx), Some(sfx)) = (&self.ctx, &self.sfx_gain) else {
            return;
        };
        let t = ctx.current_time() + delay_secs;
        let (Ok(osc), Ok(gn)) = (ctx.create_oscillator(), ctx.create_gain()) else {
            return;
        };
        osc.set_type(osc_type);
        let _ = osc.frequency().set_value_at_time(freq, t);
        let _ = gn.gain().set_value_at_time(0.0, t);
        let _ = gn.gain().linear_ramp_to_value_at_time(peak_gain, t + 0.008);
        let _ = gn
            .gain()
            .exponential_ramp_to_value_at_time(0.0001, t + dur_secs);
        let _ = osc.connect_with_audio_node(&gn);
        let _ = gn.connect_with_audio_node(sfx);
        let _ = osc.start_with_when(t);
        let _ = osc.stop_with_when(t + dur_secs + 0.02);
    }

    #[cfg(target_arch = "wasm32")]
    fn play_noise(&mut self, dur_secs: f64, gain: f32, lowpass_hz: f32) {
        let (Some(ctx), Some(sfx)) = (&self.ctx, &self.sfx_gain) else {
            return;
        };
        let sr = ctx.sample_rate().max(22050.0);
        let n = ((sr as f64) * dur_secs).max(64.0) as u32;
        let Ok(buf) = ctx.create_buffer(1, n, sr) else {
            return;
        };
        let mut samples = vec![0.0f32; n as usize];
        for (i, s) in samples.iter_mut().enumerate() {
            let decay = 1.0 - (i as f32) / (n as f32);
            let white = ((self.rng.next_u32() as f32) / (u32::MAX as f32)) * 2.0 - 1.0;
            *s = white * decay;
        }
        let _ = buf.copy_to_channel(&samples, 0);
        if let (Ok(src), Ok(flt), Ok(gn)) = (
            ctx.create_buffer_source(),
            ctx.create_biquad_filter(),
            ctx.create_gain(),
        ) {
            src.set_buffer(Some(&buf));
            flt.set_type(web_sys::BiquadFilterType::Lowpass);
            let _ = flt
                .frequency()
                .set_value_at_time(lowpass_hz, ctx.current_time());
            let _ = gn.gain().set_value_at_time(gain, ctx.current_time());
            let _ = src.connect_with_audio_node(&flt);
            let _ = flt.connect_with_audio_node(&gn);
            let _ = gn.connect_with_audio_node(sfx);
            let _ = src.start();
        }
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_arch = "wasm32")]
fn biome_filter_freq(theme: WorldTheme) -> f32 {
    match theme {
        WorldTheme::ClassicOverworld => 480.0,
        WorldTheme::CrystalCavesLabs => 240.0,
        WorldTheme::RuinsAndDesertTemples => 680.0,
        WorldTheme::EnchantedForest => 420.0,
        WorldTheme::FloatingIslands => 760.0,
    }
}

thread_local! {
    static GLOBAL_AUDIO: RefCell<AudioEngine> = RefCell::new(AudioEngine::new());
}

pub fn play_global_sound(cue: &SoundCue) -> Option<String> {
    GLOBAL_AUDIO.with(|cell| cell.borrow_mut().play(cue))
}

pub fn set_global_muted(muted: bool) {
    GLOBAL_AUDIO.with(|cell| cell.borrow_mut().set_muted(muted));
}

pub fn set_global_volumes(master: f32, sfx: f32, ambience: f32) {
    GLOBAL_AUDIO.with(|cell| cell.borrow_mut().set_volumes(master, sfx, ambience));
}

pub fn set_global_popup_ducked(ducked: bool) {
    GLOBAL_AUDIO.with(|cell| cell.borrow_mut().set_popup_ducked(ducked));
}

pub fn set_global_biome_ambience(theme: WorldTheme) {
    GLOBAL_AUDIO.with(|cell| cell.borrow_mut().ensure_biome_ambience(theme));
}

pub fn global_audio_settings() -> AudioSettings {
    GLOBAL_AUDIO.with(|cell| cell.borrow().settings())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audio_defaults_60_percent_and_instant_mute_zeroes_gain() {
        let mut engine = AudioEngine::new();
        assert!(!engine.settings().muted);
        assert!((engine.settings().master_volume - 0.60).abs() < 0.001);
        assert!(engine.settings().effective_master_gain() > 0.0);

        engine.set_muted(true);
        assert_eq!(engine.settings().effective_master_gain(), 0.0);

        // Captions still emit when muted!
        let cap = engine.play(&SoundCue::Advancement {
            name: "Bookworm".to_string(),
        });
        assert_eq!(cap.as_deref(), Some("[★ Advancement made: Bookworm]"));
    }
}

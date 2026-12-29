//! What a press on a settings row does: the edit of a value (Enter) and the switch of a
//! toggle (Space), each saved to the settings.

use super::*;

impl SettingsView {
    /// Validates and commits the current edit buffer. On success, clears `self.feedback`.
    /// On failure, sets `self.feedback` to an explanatory message and leaves `settings`
    /// unchanged so the caller can keep the field in edit mode.
    pub(super) fn apply_edit(&mut self, settings: &mut Settings) {
        let value = self.edit_buffer.clone();
        self.feedback = None;

        if self.is_icon_section() {
            let icon_keys = self.get_icon_keys(settings);
            if let Some(key) = icon_keys.get(self.row) {
                let icon = match self.section {
                    SettingsSection::Icons => settings.icons.get_mut(key),
                    SettingsSection::Stars => settings.stars.get_mut(key),
                    SettingsSection::Planets => settings.planets.get_mut(key),
                    _ => None,
                };
                // Without a symbol cell the colour sits in the symbol's column.
                let field = if self.shows_symbol(key) { self.col } else { self.col + 1 };
                if let Some(icon) = icon {
                    match field {
                        1 => {
                            info!("Updated icon char for '{}': '{}'", key, value);
                            icon.char = value;
                        }
                        2 => {
                            if value.trim().is_empty() || crate::theme::parse_rgb(value.trim()).is_some() {
                                info!("Updated icon color for '{}': '{}'", key, value);
                                icon.color = value;
                            } else {
                                self.feedback = Some(
                                    "Invalid color. Use a name (e.g. orange), #rrggbb, or r,g,b".to_string(),
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
        } else {
            match self.section {
                SettingsSection::JournalReader => match self.row_label(settings).as_deref() {
                    Some("Journal Directory") => {
                        info!("Updated journal directory: '{}'", value);
                        settings.journal_reader.journal_directory = value;
                    }
                    Some("Action at Shutdown") => {
                        if let Ok(action) = ActionAtShutdownSignal::from_str(&value) {
                            info!("Updated shutdown action: {}", action);
                            settings.journal_reader.action_at_shutdown_signal = action;
                        } else {
                            warn!("Invalid shutdown action value: '{}'", value);
                            self.feedback = Some("Expected: Exit, Nothing, or Continue".to_string());
                        }
                    }
                    Some("edcas API URL") => {
                        info!("Updated edcas API URL: '{}'", value);
                        settings.api_url = value;
                    }
                    Some("EDDN URL") => {
                        info!("Updated EDDN URL: '{}'", value);
                        settings.eddn_url = value;
                    }
                    _ => {}
                },
                SettingsSection::Appearance => {
                    if self.row == 0 {
                        if value.trim().is_empty() || crate::theme::parse_rgb(value.trim()).is_some() {
                            info!("Updated appearance color: '{}'", value);
                            settings.appearance.color = value;
                        } else {
                            self.feedback = Some(
                                "Invalid color. Use a name (e.g. orange), #rrggbb, or r,g,b".to_string(),
                            );
                        }
                    }
                }
                SettingsSection::GalaxyMap => {
                    use crate::settings::galaxy_map::{MAX_STARS, MIN_STARS};
                    let label = self.row_label(settings);
                    match value.trim().replace(['_', ',', '.', ' '], "").parse::<u32>() {
                        Ok(n) if (MIN_STARS..=MAX_STARS).contains(&n) => match label.as_deref() {
                            Some("Stars Near Focus") => {
                                settings.galaxy_map.nearby_stars = n;
                                info!("Updated galaxy map stars near focus: {n}");
                            }
                            Some("Stars Sampled Around") => {
                                settings.galaxy_map.sampled_stars = n;
                                info!("Updated galaxy map sampled stars: {n}");
                            }
                            _ => {}
                        },
                        _ => {
                            self.feedback = Some(format!("Must be a whole number {MIN_STARS}-{MAX_STARS}"));
                        }
                    }
                }
                section if section.is_graphics() => match self.row_label(settings).as_deref() {
                    Some("  Tint Strength %") => match value.trim().trim_end_matches('%').trim().parse::<u8>() {
                        Ok(n) if n <= 100 => {
                            settings.game_graphics.ground_tint_strength = n;
                            info!("Updated ground tint strength: {n} %");
                        }
                        _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                    },
                    Some("  Cloud Strength %") => match value.trim().trim_end_matches('%').trim().parse::<u8>() {
                        Ok(n) if n <= 100 => {
                            settings.game_graphics.planet_clouds_strength = n;
                            info!("Updated planet cloud strength: {n} %");
                        }
                        _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                    },
                    Some(label @ ("  Cloud Thickness (%)" | "  Cloud Edge Softness (%)" | "  Fog Density (%)" | "  Dust Strength (%)" | "  Dust Height (%)" | "  Dust Between Gusts (%)" | "  Sand Grains (%)" | "  Detail Strength (%)" | "  Canopy Frost Strength (%)" | "  Lamp Glow in Fog (%)" | "  Star Light Strength (%)")) => {
                        match value.trim().trim_end_matches('%').trim().parse::<u16>() {
                            Ok(n) if n <= MAX_LOOK_PERCENT => {
                                let g = &mut settings.game_graphics;
                                match label {
                                    "  Cloud Thickness (%)" => g.planet_cloud_thickness = n,
                                    "  Cloud Edge Softness (%)" => g.planet_cloud_softness = n,
                                    "  Canopy Frost Strength (%)" => g.planet_canopy_frost_strength = n,
                                    "  Lamp Glow in Fog (%)" => g.planet_lamp_glow = n,
                                    "  Star Light Strength (%)" => g.set_star_light_strength(n),
                                    "  Dust Strength (%)" => g.planet_dust_strength = n,
                                    "  Dust Height (%)" => g.planet_dust_height = n,
                                    "  Dust Between Gusts (%)" => g.planet_dust_steady = n,
                                    "  Sand Grains (%)" => g.planet_dust_grains = n,
                                    "  Aurora Strength (%)" => g.planet_aurora_strength = n,
                                    "  Detail Strength (%)" => g.ground_detail_strength = n,
                                    _ => g.planet_fog_density = n,
                                }
                                info!("Updated {label}: {n}");
                            }
                            _ => self.feedback = Some(format!("Must be a whole number 0-{MAX_LOOK_PERCENT}")),
                        }
                    }
                    Some(label @ (crate::post_effects::LIFT_LABEL | crate::post_effects::GAMMA_LABEL | crate::post_effects::GAIN_LABEL)) => match crate::post_effects::parse_rgb(&value) {
                        Some(v) => {
                            let p = &mut settings.game_graphics.post;
                            match label {
                                crate::post_effects::LIFT_LABEL => p.lift = v,
                                crate::post_effects::GAMMA_LABEL => p.gamma = v,
                                _ => p.gain = v,
                            }
                            info!("Updated {}: {}", label.trim(), crate::post_effects::rgb_text(v));
                        }
                        None => self.feedback = Some("Three numbers 0-2 (red, green, blue; 1 is neutral), or one for all three".to_string()),
                    },
                    Some(crate::post_effects::TEMPERATURE_LABEL) => match value.trim().trim_end_matches('K').trim().parse::<u16>() {
                        Ok(n) if crate::post_effects::TEMPERATURE_RANGE.contains(&n) => {
                            settings.game_graphics.post.colour_temperature = n;
                            info!("Updated colour temperature: {n} K");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (kelvin; 6500 is neutral)", crate::post_effects::TEMPERATURE_RANGE.start(), crate::post_effects::TEMPERATURE_RANGE.end())),
                    },
                    Some(crate::post_effects::COLOUR_BLINDNESS_LABEL) => match ColourBlindness::ALL.iter().find(|c| c.name().eq_ignore_ascii_case(value.trim())) {
                        Some(c) => {
                            settings.game_graphics.post.colour_blindness = *c;
                            info!("Updated colour blindness: {}", c.name());
                        }
                        None => self.feedback = Some("Expected: Protanopia, Deuteranopia or Tritanopia".to_string()),
                    },
                    Some(label) if crate::post_effects::EFFECTS.iter().any(|e| e.strength_label == Some(label)) => {
                        let (effect, top) = crate::post_effects::EFFECTS.iter().find(|e| e.strength_label == Some(label)).map(|e| (e.name, e.max)).unwrap_or_default();
                        match value.trim().trim_end_matches('%').trim().parse::<u16>() {
                            Ok(n) if n <= top => {
                                if let Some(e) = settings.game_graphics.post.get_mut(effect) {
                                    e.strength = n;
                                    info!("Updated post effect {effect} strength: {n} %");
                                }
                            }
                            _ => self.feedback = Some(format!("Must be a whole number 0-{top}")),
                        }
                    }
                    Some("  Dust Reach (km)") => match value.trim().trim_end_matches("km").trim().parse::<u16>() {
                        Ok(n) if DUST_REACH_RANGE.contains(&n) => {
                            settings.game_graphics.planet_dust_reach_km = n;
                            info!("Updated planet dust reach: {n} km");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (kilometres)", DUST_REACH_RANGE.start(), DUST_REACH_RANGE.end())),
                    },
                    Some("  Fog Depth (m)") => match value.trim().trim_end_matches('m').trim().parse::<u16>() {
                        Ok(n) if FOG_DEPTH_RANGE.contains(&n) => {
                            settings.game_graphics.planet_fog_depth = n;
                            info!("Updated planet fog depth: {n} m");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (metres)", FOG_DEPTH_RANGE.start(), FOG_DEPTH_RANGE.end())),
                    },
                    Some("  Hue Shift (°)") => match value.trim().trim_end_matches('°').trim().parse::<u16>() {
                        Ok(n) if n < 360 => {
                            settings.game_graphics.hud_hue_shift = n;
                            info!("Updated HUD hue shift: {n}°");
                        }
                        _ => self.feedback = Some("Must be a whole number 0-359 (degrees)".to_string()),
                    },
                    Some("  HUD Brightness (%)") => match value.trim().trim_end_matches('%').trim().parse::<u16>() {
                        Ok(n) if HUD_BRIGHTNESS_RANGE.contains(&n) => {
                            settings.game_graphics.hud_brightness = n;
                            info!("Updated HUD brightness: {n} %");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (percent)", HUD_BRIGHTNESS_RANGE.start(), HUD_BRIGHTNESS_RANGE.end())),
                    },
                    Some(label) if GAUGE_ROWS.iter().any(|(look, colour, _)| *look == label || *colour == label) => {
                        let row = GAUGE_ROWS.iter().find(|(look, colour, _)| *look == label || *colour == label);
                        if let Some((&(look_label, _, _), gauge)) = row.and_then(|row| settings.game_graphics.hud_gauges.get_mut(row.2).map(|gauge| (row, gauge))) {
                            if look_label == label {
                                match GAUGE_LOOKS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                                    Some(i) => {
                                        gauge.look = [GaugeLook::Elite, GaugeLook::Spectrum, GaugeLook::Colour][i];
                                        info!("Updated {label}: {}", GAUGE_LOOKS[i]);
                                    }
                                    None => self.feedback = Some("Expected: Elite, Spectrum or Colour".to_string()),
                                }
                            } else {
                                match parse_fade3(&value) {
                                    Some((colour, mid, to)) => {
                                        (gauge.colour, gauge.fade_mid, gauge.fade_to) = (colour, mid, to);
                                        info!("Updated {}: {}", label.trim(), gauge.shown());
                                    }
                                    None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name; two or three with > between them fade along the gauge".to_string()),
                                }
                            }
                        }
                    }
                    Some(LIFE_SHOWS_ROW) => match LIFE_SHOWS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                        Some(i) => {
                            settings.game_graphics.info_panel_parts.life_shows = [LifeShows::Distance, LifeShows::ValueRange][i];
                            info!("Updated what the info panel shows of a body with life: {}", LIFE_SHOWS[i]);
                        }
                        None => self.feedback = Some("Expected: Distance or Value Range".to_string()),
                    },
                    Some(label) if INFO_PANEL_ROWS.contains(&label) => {
                        let g = &mut settings.game_graphics;
                        let row = INFO_PANEL_ROWS.iter().position(|r| *r == label).unwrap_or(0);
                        match row {
                            0 => match INFO_PANEL_LOOKS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                                Some(l) => {
                                    g.info_panel_colour.look = [PartLook::Elite, PartLook::Colour][l];
                                    info!("Updated the info panel's colour: {}", INFO_PANEL_LOOKS[l]);
                                }
                                None => self.feedback = Some("Expected: HUD or Colour".to_string()),
                            },
                            1 => match parse_fade(&value) {
                                Some((colour, fade_to)) => {
                                    (g.info_panel_colour.colour, g.info_panel_colour.fade_to) = (colour, fade_to);
                                    info!("Updated the info panel's own colour: {}", g.info_panel_colour.colour_text());
                                }
                                None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name; two with > between them fade".to_string()),
                            },
                            2 => match FADE_WAYS.iter().position(|w| w.eq_ignore_ascii_case(value.trim())) {
                                Some(w) => {
                                    g.info_panel_colour.fade_way = [FadeWay::Across, FadeWay::Up][w];
                                    info!("Updated the info panel's fade: {}", FADE_WAYS[w]);
                                }
                                None => self.feedback = Some("Expected: Across or Up".to_string()),
                            },
                            _ => match value.trim().trim_end_matches('%').trim().parse::<u8>() {
                                Ok(n) if n <= 100 => {
                                    if row == 3 {
                                        g.info_panel_x = n;
                                    } else {
                                        g.info_panel_y = n;
                                    }
                                    info!("Updated the info panel's place: {} % across, {} % down", g.info_panel_x, g.info_panel_y);
                                }
                                _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                            },
                        }
                    }
                    Some(label) if HUD_PART_ROWS.iter().any(|(look, colour, fade)| [*look, *colour, *fade].contains(&label)) => {
                        let i = HUD_PART_ROWS.iter().position(|(look, colour, fade)| [*look, *colour, *fade].contains(&label)).unwrap_or(0);
                        let name = settings.game_graphics.hud_parts.list()[i].0;
                        if let Some(part) = settings.game_graphics.hud_parts.get_mut(name) {
                            if label == HUD_PART_ROWS[i].0 {
                                match PART_LOOKS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                                    Some(l) => {
                                        part.look = [PartLook::Elite, PartLook::Turned, PartLook::Colour][l];
                                        info!("Updated the HUD's {name}: {}", PART_LOOKS[l]);
                                    }
                                    None => self.feedback = Some("Expected: Elite, Turned or Colour".to_string()),
                                }
                            } else if label == HUD_PART_ROWS[i].2 {
                                match FADE_WAYS.iter().position(|w| w.eq_ignore_ascii_case(value.trim())) {
                                    Some(w) => {
                                        part.fade_way = [FadeWay::Across, FadeWay::Up][w];
                                        info!("Updated the fade of the HUD's {name}: {}", FADE_WAYS[w]);
                                    }
                                    None => self.feedback = Some("Expected: Across or Up".to_string()),
                                }
                            } else {
                                match parse_fade(&value) {
                                    Some((colour, fade_to)) => {
                                        (part.colour, part.fade_to) = (colour, fade_to);
                                        info!("Updated {}: {}", label.trim(), part.colour_text());
                                    }
                                    None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name; two with > between them fade".to_string()),
                                }
                            }
                        }
                    }
                    Some(label) if ACCENT_LABELS[1..].contains(&label) => {
                        let elite = value.trim().is_empty() || value.trim().eq_ignore_ascii_case(ACCENT_ELITE);
                        if elite || crate::theme::parse_rgb(&value).is_some() {
                            let g = &mut settings.game_graphics;
                            let colour = if label == ACCENT_LABELS[1] {
                                &mut g.hud_marked_colour
                            } else if label == ACCENT_LABELS[2] {
                                &mut g.hud_active_colour
                            } else {
                                &mut g.hud_warning_colour
                            };
                            *colour = if elite { String::new() } else { value.trim().to_string() };
                            info!("Updated {}: {}", label.trim(), if elite { ACCENT_ELITE } else { value.trim() });
                        } else {
                            self.feedback = Some("Use #rrggbb, r,g,b, a colour name or Elite".to_string());
                        }
                    }
                    Some(label) if HOLOGRAM_ROWS.iter().any(|(_, colour)| *colour == label) => match crate::theme::parse_rgb(&value) {
                        Some(_) => {
                            let g = &mut settings.game_graphics;
                            *(if label == HOLOGRAM_ROWS[0].1 { &mut g.hud_hologram_colour } else { &mut g.hud_target_hologram_colour }) = value.trim().to_string();
                            info!("Updated {}: {}", label.trim(), value.trim());
                        }
                        None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name".to_string()),
                    },
                    Some("  Tint Mode") => match TINT_MODES.iter().position(|m| m.eq_ignore_ascii_case(value.trim())) {
                        Some(i) => {
                            settings.game_graphics.ground_tint_mode = if i == 0 { TintMode::PerPlanet } else { TintMode::Fixed };
                            info!("Updated ground tint mode: {}", TINT_MODES[i]);
                        }
                        None => self.feedback = Some("Expected: Per planet or Fixed colour".to_string()),
                    },
                    Some("  Tint Colour") => match crate::theme::parse_rgb(&value) {
                        Some(_) => {
                            settings.game_graphics.ground_tint_colour = value.trim().to_string();
                            info!("Updated ground tint colour: {}", value.trim());
                        }
                        None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name".to_string()),
                    },
                    Some("Game Folder") => {
                        info!("Updated game folder: '{}'", value.trim());
                        // The folder named until now keeps nothing of EDCAS's in its dxvk.conf.
                        let before = crate::ground_tint::game_dir(settings);
                        settings.game_graphics.game_folder = value.trim().to_string();
                        if let Some(before) = before.filter(|b| crate::ground_tint::game_dir(settings).as_ref() != Some(b)) {
                            match crate::dxvk_config::sync(&before, false) {
                                Ok(o) if o.changed() => info!("DXVK setting, the folder before: {}", o.message().0),
                                Ok(_) => {}
                                Err(e) => warn!("DXVK setting, the folder before: {e}"),
                            }
                        }
                        self.sync_dxvk(settings);
                    }
                    Some("Graphics Folder") => {
                        info!("Updated game graphics folder: '{}'", value.trim());
                        settings.game_graphics.folder = value.trim().to_string();
                        self.sync_graphics(settings);
                        self.sync_draw_distance(settings);
                    }
                    Some(label) => {
                        if let Some(o) = game_graphics::option_by_label(label) {
                            match o.kind.normalize(&value) {
                                // Setting a value opts in to it.
                                Ok(v) => {
                                    info!("Game graphics override {}: {}", o.id, v);
                                    settings.game_graphics.options.insert(o.id.to_string(), OverrideChoice { enabled: true, value: v });
                                    if o.id == game_graphics::DRAW_DISTANCE.id {
                                        self.sync_draw_distance(settings);
                                    } else {
                                        self.sync_graphics(settings);
                                    }
                                }
                                Err(e) => self.feedback = Some(e),
                            }
                        }
                    }
                    None => {}
                },
                SettingsSection::Cuppy => match self.row_label(settings).as_deref() {
                    Some(CUPPY_READING) => match CUPPY_READINGS.iter().position(|r| r.eq_ignore_ascii_case(value.trim())) {
                        Some(i) => {
                            settings.game_graphics.cuppy.reading = CUPPY_READING_CHOICES[i];
                            info!("Updated how long Cuppy's bubble stays: {}", CUPPY_READINGS[i]);
                        }
                        None => self.feedback = Some("Expected: Normal, Long or Very Long".to_string()),
                    },
                    Some(CUPPY_TRADE) => match CUPPY_TRADES.iter().position(|t| t.eq_ignore_ascii_case(value.trim())) {
                        Some(i) => {
                            settings.game_graphics.cuppy.trade = CUPPY_TRADE_CHOICES[i];
                            info!("Updated the trade Cuppy goes by: {}", CUPPY_TRADES[i]);
                        }
                        None => self.feedback = Some(format!("Expected: {}", CUPPY_TRADES.join(", "))),
                    },
                    Some(label) if CUPPY_ROWS.contains(&label) => {
                        let c = &mut settings.game_graphics.cuppy;
                        let row = CUPPY_ROWS.iter().position(|r| *r == label).unwrap_or(0);
                        let percent = value.trim().trim_end_matches('%').trim().parse::<u16>().ok();
                        match (row, percent) {
                            (0, _) => match CUPPY_TALKS.iter().position(|t| t.eq_ignore_ascii_case(value.trim())) {
                                Some(i) => {
                                    c.talk = CUPPY_TALK_CHOICES[i];
                                    info!("Updated how often Cuppy talks: {}", CUPPY_TALKS[i]);
                                }
                                None => self.feedback = Some("Expected: Warnings Only, Rarely, Sometimes or Often".to_string()),
                            },
                            (3, Some(n)) if CUPPY_SIZE_RANGE.contains(&n) => {
                                c.size = n;
                                info!("Updated Cuppy's size: {n} %");
                            }
                            (3, _) => self.feedback = Some(format!("Must be a whole number {}-{} (percent)", CUPPY_SIZE_RANGE.start(), CUPPY_SIZE_RANGE.end())),
                            (_, Some(n)) if n <= 100 => {
                                *(if row == 1 { &mut c.x } else { &mut c.y }) = n as u8;
                                info!("Updated Cuppy's place: {} % across, {} % down", c.x, c.y);
                            }
                            _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                        }
                    }
                    _ => {}
                },
                SettingsSection::Alerts => {
                    let label = self.row_label(settings);
                    if let Ok(n) = value.trim().parse::<u8>() {
                        match label.as_deref() {
                            Some("  Bio Threshold") => {
                                settings.alerts.high_bio_threshold = n;
                                info!("Updated high bio threshold: {n}");
                            }
                            Some("  Geo Threshold") => {
                                settings.alerts.high_geo_threshold = n;
                                info!("Updated high geo threshold: {n}");
                            }
                            Some("  Voice Volume %") => {
                                if n <= 100 {
                                    settings.alerts.voice_volume = n;
                                    info!("Updated voice volume: {}%", settings.alerts.voice_volume);
                                } else {
                                    self.feedback = Some("Must be 0-100".to_string());
                                }
                            }
                            _ => {}
                        }
                    } else {
                        warn!("Invalid threshold value: '{}'", value);
                        self.feedback = Some("Must be a whole number 0-255".to_string());
                    }
                }
                _ => {}
            }
        }
    }

    /// Toggles the boolean setting at the focused section/row.
    pub(super) fn toggle_bool(&mut self, settings: &mut Settings) {
        match self.section {
            section if section.is_graphics() => match self.row_label(settings).as_deref() {
                Some("Planet Ground Tint") => {
                    let g = &mut settings.game_graphics;
                    g.ground_tint = !g.ground_tint;
                    info!("Toggled planet ground tint: {}", g.ground_tint);
                }
                Some("Ground Detail") => {
                    let g = &mut settings.game_graphics;
                    g.ground_detail = !g.ground_detail;
                    info!("Toggled ground detail: {}", g.ground_detail);
                }
                Some("Planet Clouds") => {
                    let g = &mut settings.game_graphics;
                    g.planet_clouds = !g.planet_clouds;
                    info!("Toggled planet clouds: {}", g.planet_clouds);
                }
                Some("  Volumetric Clouds (costs FPS)") => {
                    let g = &mut settings.game_graphics;
                    g.planet_clouds_volumetric = !g.planet_clouds_volumetric;
                    info!("Toggled volumetric planet clouds: {}", g.planet_clouds_volumetric);
                }
                Some("  Cloud Shadows (costs FPS)") => {
                    let g = &mut settings.game_graphics;
                    g.planet_cloud_shadows = !g.planet_cloud_shadows;
                    info!("Toggled planet cloud shadows: {}", g.planet_cloud_shadows);
                }
                Some("Ground Fog") => {
                    let g = &mut settings.game_graphics;
                    g.planet_fog = !g.planet_fog;
                    info!("Toggled planet ground fog: {}", g.planet_fog);
                }
                Some("Aurora") => {
                    let g = &mut settings.game_graphics;
                    g.planet_aurora = !g.planet_aurora;
                    info!("Toggled the aurora: {}", g.planet_aurora);
                }
                Some("Wind-blown Dust") => {
                    let g = &mut settings.game_graphics;
                    g.planet_dust = !g.planet_dust;
                    info!("Toggled wind-blown dust: {}", g.planet_dust);
                }
                Some(crate::thread_placement::LABEL) => {
                    let g = &mut settings.game_graphics;
                    g.thread_placement = !g.thread_placement;
                    info!("Toggled the thread placement: {}", g.thread_placement);
                }
                Some(crate::dxvk_config::LABEL) => {
                    let g = &mut settings.game_graphics;
                    g.dxvk_cached_buffers = !g.dxvk_cached_buffers;
                    info!("Toggled DXVK's faster buffer reads: {}", g.dxvk_cached_buffers);
                    self.sync_dxvk(settings);
                }
                Some("Canopy Frost") => {
                    let g = &mut settings.game_graphics;
                    g.planet_canopy_frost = !g.planet_canopy_frost;
                    info!("Toggled canopy frost: {}", g.planet_canopy_frost);
                }
                Some(label) if INFO_PANEL_PARTS.contains(&label) => {
                    if let Some(part) = info_panel_part(&mut settings.game_graphics.info_panel_parts, label) {
                        *part = !*part;
                        info!("Toggled the info panel's part{label}: {}", *part);
                    }
                }
                Some(INFO_PANEL) => {
                    let g = &mut settings.game_graphics;
                    g.info_panel = !g.info_panel;
                    info!("Toggled the in-game info panel: {}", g.info_panel);
                }
                Some("HUD Colour") => {
                    let g = &mut settings.game_graphics;
                    g.hud_colour = !g.hud_colour;
                    info!("Toggled HUD colour: {}", g.hud_colour);
                }
                Some(label) if label == ACCENT_LABELS[0] => {
                    let g = &mut settings.game_graphics;
                    g.hud_keep_accents = !g.hud_keep_accents;
                    info!("Toggled keeping Elite's HUD accents: {}", g.hud_keep_accents);
                }
                Some("Ship Hologram Colour") => {
                    let g = &mut settings.game_graphics;
                    g.hud_hologram = !g.hud_hologram;
                    info!("Toggled ship hologram colour: {}", g.hud_hologram);
                }
                Some(super::SHIP_KIT_LABEL) => {
                    let g = &mut settings.game_graphics;
                    g.hud_ship_kit = !g.hud_ship_kit;
                    info!("Toggled ship kit in the ship's hologram: {}", g.hud_ship_kit);
                }
                Some("Target Hologram Colour") => {
                    let g = &mut settings.game_graphics;
                    g.hud_target_hologram = !g.hud_target_hologram;
                    info!("Toggled target hologram colour: {}", g.hud_target_hologram);
                }
                Some(crate::post_effects::DOWNSCALE_LABEL) => {
                    let p = &mut settings.game_graphics.post;
                    p.supersampling_downscale = !p.supersampling_downscale;
                    info!("Toggled supersampling downscale: {}", p.supersampling_downscale);
                }
                Some(crate::post_effects::TAA_LABEL) => {
                    let p = &mut settings.game_graphics.post;
                    p.temporal_aa = !p.temporal_aa;
                    info!("Toggled temporal anti-aliasing (beta): {}", p.temporal_aa);
                }
                Some(label) if crate::post_effects::EFFECTS.iter().any(|e| e.label == label) => {
                    let effect = crate::post_effects::EFFECTS.iter().find(|e| e.label == label).map(|e| e.name).unwrap_or_default();
                    if let Some(e) = settings.game_graphics.post.get_mut(effect) {
                        e.on = !e.on;
                        info!("Toggled post effect {effect}: {}", e.on);
                    }
                }
                Some("Star Light Colour") => {
                    let g = &mut settings.game_graphics;
                    g.star_light = !g.star_light;
                    info!("Toggled star light colour: {}", g.star_light);
                }
                Some("  Witch Space Rainbow") => {
                    let g = &mut settings.game_graphics;
                    g.star_light_rainbow = !g.star_light_rainbow;
                    info!("Toggled witch space rainbow: {}", g.star_light_rainbow);
                }
                Some("Atmosphere in Analysis Mode") => {
                    let g = &mut settings.game_graphics;
                    g.analysis_air = !g.analysis_air;
                    info!("Toggled atmosphere in analysis mode: {}", g.analysis_air);
                }
                Some("Black Hole Lens and Disc") => {
                    let g = &mut settings.game_graphics;
                    g.black_holes = !g.black_holes;
                    info!("Toggled black hole lens and disc: {}", g.black_holes);
                }
                Some("Manage Override File") => {
                    let g = &mut settings.game_graphics;
                    g.manage = !g.manage;
                    info!("Toggled game graphics management: {}", g.manage);
                    if g.manage {
                        // Keep what the player already set in the file by hand.
                        if let Some(dir) = game_graphics::graphics_dir(settings) {
                            match game_graphics::adopt_existing(&mut settings.game_graphics, &dir) {
                                Ok(n) if n > 0 => info!("Adopted {n} override(s) from the game's file"),
                                Ok(_) => {}
                                Err(e) => warn!("{e}"),
                            }
                        }
                    }
                    self.sync_graphics(settings);
                }
                Some(label) if label == game_graphics::DRAW_DISTANCE.label => {
                    let o = &game_graphics::DRAW_DISTANCE;
                    let choice = settings
                        .game_graphics
                        .options
                        .entry(o.id.to_string())
                        .or_insert_with(|| OverrideChoice { enabled: false, value: o.suggested.to_string() });
                    choice.enabled = !choice.enabled;
                    if choice.enabled {
                        // A value the player set in the file by hand is kept, not replaced by the suggestion.
                        if let Some(own) = game_graphics::graphics_dir(settings).and_then(|d| crate::draw_distance::hand_set(&d)) {
                            info!("Model draw distance: took {own} from the game's file");
                            settings.game_graphics.options.insert(o.id.to_string(), OverrideChoice { enabled: true, value: own });
                        }
                    }
                    let choice = &settings.game_graphics.options[o.id];
                    info!("Toggled model draw distance: {} ({})", choice.enabled, choice.value);
                    self.sync_draw_distance(settings);
                }
                Some(label) => {
                    if let Some(o) = game_graphics::option_by_label(label) {
                        let choice = settings
                            .game_graphics
                            .options
                            .entry(o.id.to_string())
                            .or_insert_with(|| OverrideChoice { enabled: false, value: o.suggested.to_string() });
                        choice.enabled = !choice.enabled;
                        if choice.value.trim().is_empty() {
                            choice.value = o.suggested.to_string();
                        }
                        info!("Toggled game graphics override {}: {}", o.id, choice.enabled);
                        self.sync_graphics(settings);
                    }
                }
                None => {}
            },
            SettingsSection::Cuppy => match self.row_label(settings).as_deref() {
                Some(CUPPY) => {
                    let on = !settings.game_graphics.cuppy.enabled;
                    // Off always works; on only where it can be drawn.
                    match cuppy_missing(settings).filter(|_| on) {
                        Some(missing) => self.feedback = Some(missing.to_string()),
                        None => {
                            self.feedback = None;
                            settings.game_graphics.cuppy.enabled = on;
                            info!("Toggled Cuppy: {on}");
                        }
                    }
                }
                Some(CUPPY_IN_HUD) => {
                    let c = &mut settings.game_graphics.cuppy;
                    c.in_hud = !c.in_hud;
                    info!("Toggled Cuppy in the ship's HUD: {}", c.in_hud);
                }
                Some(CUPPY_PLAY) => {
                    let c = &mut settings.game_graphics.cuppy;
                    c.play = !c.play;
                    info!("Toggled whether Cuppy notices how you play: {}", c.play);
                }
                Some(CUPPY_SIDE) => {
                    let c = &mut settings.game_graphics.cuppy;
                    c.side = !c.side;
                    info!("Toggled whether Cuppy takes the side of your Power: {}", c.side);
                }
                Some(CUPPY_LORE) => {
                    let c = &mut settings.game_graphics.cuppy;
                    c.lore = !c.lore;
                    info!("Toggled whether Cuppy talks about the galaxy: {}", c.lore);
                }
                Some(CUPPY_PLANETS) => {
                    let c = &mut settings.game_graphics.cuppy;
                    c.special_planets = !c.special_planets;
                    info!("Toggled Cuppy's remarks on special planets: {}", c.special_planets);
                }
                _ => {}
            },
            SettingsSection::Explorer => {
                settings.explorer.include_system_name = !settings.explorer.include_system_name;
                info!("Toggled include_system_name: {}", settings.explorer.include_system_name);
            }
            SettingsSection::JournalReader => match self.row_label(settings).as_deref() {
                Some("Send to edcas API") => {
                    settings.edcas_api_enabled = !settings.edcas_api_enabled;
                    info!("Toggled edcas API upload: {}", settings.edcas_api_enabled);
                }
                Some("Send to EDDN") => {
                    settings.eddn_enabled = !settings.eddn_enabled;
                    info!("Toggled EDDN upload: {}", settings.eddn_enabled);
                }
                Some("EDDN Test Mode") => {
                    settings.eddn_send_as_test = !settings.eddn_send_as_test;
                    info!("Toggled EDDN test mode: {}", settings.eddn_send_as_test);
                }
                _ => {}
            },
            SettingsSection::Alerts => {
                let label = self.row_label(settings);
                let a = &mut settings.alerts;
                match label.as_deref() {
                    Some("Alerts Enabled") => a.enabled = !a.enabled,
                    Some("Voice (TTS)") => a.voice = !a.voice,
                    Some("Low Fuel") => a.low_fuel = !a.low_fuel,
                    Some("Overheating") => a.overheating = !a.overheating,
                    Some("Being Interdicted") => a.interdiction = !a.interdiction,
                    Some("In Danger") => a.in_danger = !a.in_danger,
                    Some("Low Oxygen") => a.low_oxygen = !a.low_oxygen,
                    Some("Low Health") => a.low_health = !a.low_health,
                    Some("Non-Human Signal") => a.non_human_signal = !a.non_human_signal,
                    Some("Guardian Signal") => a.guardian_signal = !a.guardian_signal,
                    Some("Bio Signals") => a.bio_signals = !a.bio_signals,
                    Some("High Bio Signals") => a.high_bio_signals = !a.high_bio_signals,
                    Some("High Geo Signals") => a.high_geo_signals = !a.high_geo_signals,
                    Some("Undiscovered Valuable Body") => a.valuable_body = !a.valuable_body,
                    Some("Carrier Jump Ready") => a.carrier_jump_ready = !a.carrier_jump_ready,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

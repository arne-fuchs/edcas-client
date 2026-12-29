//! The rows of each settings page: what the grid shows, the icon grid, and the shader mods' rows.

use super::*;

fn percent(label: &str, value: u16) -> GridRow {
    choice(label, &value.to_string())
}

fn switch(label: &str, on: bool) -> GridRow {
    GridRow { cells: vec![CellType::Label(label.to_string()), CellType::BoolValue(on)] }
}

fn choice(label: &str, chosen: &str) -> GridRow {
    GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(chosen.to_string())] }
}

impl SettingsView {
    pub(super) fn build_grid(&self, settings: &Settings) -> Vec<GridRow> {
        if matches!(self.section, SettingsSection::About | SettingsSection::Update | SettingsSection::Thanks) {
            return Vec::new();
        }
        if self.is_icon_section() {
            self.build_icon_grid(settings)
        } else {
            self.build_regular_grid(settings)
        }
    }

    pub(super) fn build_regular_grid(&self, settings: &Settings) -> Vec<GridRow> {
        match self.section {
            SettingsSection::JournalReader => vec![
                // ── Journal Reader ──────────────────────────────────────
                GridRow {
                    cells: vec![
                        CellType::Label("Journal Directory".to_string()),
                        CellType::StringValue(settings.journal_reader.journal_directory.clone()),
                    ],
                },
                GridRow { cells: vec![journal_directory_status(settings)] },
                GridRow {
                    cells: vec![
                        CellType::Label("Current Log File".to_string()),
                        CellType::Button("[ Open in default app ]"),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Action at Shutdown".to_string()),
                        CellType::StringValue(settings.journal_reader.action_at_shutdown_signal.to_string()),
                    ],
                },
                // ── edcas API ───────────────────────────────────────────
                GridRow {
                    cells: vec![CellType::Header("edcas API")],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("edcas API URL".to_string()),
                        CellType::StringValue(settings.api_url.clone()),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Send to edcas API".to_string()),
                        CellType::BoolValue(settings.edcas_api_enabled),
                    ],
                },
                GridRow {
                    cells: vec![CellType::Info(
                        "Uploads game data from your journal (systems, bodies, stations, markets, finds); \
                         never chat, friends, wing or crew names, your commander name or FID."
                            .to_string(),
                        false,
                    )],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Upload History".to_string()),
                        CellType::Button("[ Upload All Journal Logs ]"),
                    ],
                },
                // ── EDDN ────────────────────────────────────────────────
                GridRow {
                    cells: vec![CellType::Header("EDDN")],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Send to EDDN".to_string()),
                        CellType::BoolValue(settings.eddn_enabled),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("EDDN URL".to_string()),
                        CellType::StringValue(settings.eddn_url.clone()),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("EDDN Test Mode".to_string()),
                        CellType::BoolValue(settings.eddn_send_as_test),
                    ],
                },
            ],
            SettingsSection::Appearance => vec![GridRow {
                cells: vec![
                    CellType::Label("Accent Color (name, #rrggbb, or r,g,b)".to_string()),
                    CellType::StringValue(settings.appearance.color.clone()),
                ],
            }],
            SettingsSection::Explorer => vec![GridRow {
                cells: vec![
                    CellType::Label("Include System Name".to_string()),
                    CellType::BoolValue(settings.explorer.include_system_name),
                ],
            }],
            SettingsSection::GalaxyMap => vec![
                GridRow {
                    cells: vec![
                        CellType::Label("Stars Near Focus".to_string()),
                        CellType::StringValue(settings.galaxy_map.nearby_stars.to_string()),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Stars Sampled Around".to_string()),
                        CellType::StringValue(settings.galaxy_map.sampled_stars.to_string()),
                    ],
                },
            ],
            SettingsSection::ShaderMods => page_rows(self.shader_rows(settings), SHADER_PAGES[self.page]),
            SettingsSection::GameOptimizations => self.optimization_rows(settings),
            SettingsSection::GraphicsOverrides => self.override_rows(settings),
            SettingsSection::Cuppy => self.cuppy_rows(settings),
            SettingsSection::Alerts => {
                let a = &settings.alerts;
                let toggle = |label: &str, on: bool| GridRow {
                    cells: vec![CellType::Label(label.to_string()), CellType::BoolValue(on)],
                };
                vec![
                    toggle("Alerts Enabled", a.enabled),
                    toggle("Voice (TTS)", a.voice),
                    GridRow {
                        cells: vec![
                            CellType::Label("  Voice Volume %".to_string()),
                            CellType::StringValue(a.voice_volume.to_string()),
                        ],
                    },
                    GridRow {
                        cells: vec![
                            CellType::Label("  Test Voice".to_string()),
                            CellType::Button("[ Play Sample ]"),
                        ],
                    },
                    GridRow { cells: vec![CellType::Header("Hazards")] },
                    toggle("Low Fuel", a.low_fuel),
                    toggle("Overheating", a.overheating),
                    toggle("Being Interdicted", a.interdiction),
                    toggle("In Danger", a.in_danger),
                    toggle("Low Oxygen", a.low_oxygen),
                    toggle("Low Health", a.low_health),
                    GridRow { cells: vec![CellType::Header("Discoveries")] },
                    toggle("Non-Human Signal", a.non_human_signal),
                    toggle("Guardian Signal", a.guardian_signal),
                    toggle("Bio Signals", a.bio_signals),
                    toggle("High Bio Signals", a.high_bio_signals),
                    GridRow {
                        cells: vec![
                            CellType::Label("  Bio Threshold".to_string()),
                            CellType::StringValue(a.high_bio_threshold.to_string()),
                        ],
                    },
                    toggle("High Geo Signals", a.high_geo_signals),
                    GridRow {
                        cells: vec![
                            CellType::Label("  Geo Threshold".to_string()),
                            CellType::StringValue(a.high_geo_threshold.to_string()),
                        ],
                    },
                    toggle("Undiscovered Valuable Body", a.valuable_body),
                    GridRow { cells: vec![CellType::Header("Fleet Carrier")] },
                    toggle("Carrier Jump Ready", a.carrier_jump_ready),
                ]
            }
            _ => vec![],
        }
    }

    /// Cuppy's page: its switch, how it talks, what about, where it stands and what it remembers. Off, only the switch
    /// shows, and the memory as long as there is one.
    /// Every row of the Shader Mods section, each page begun by its header of [`SHADER_PAGES`]; [`page_rows`] takes
    /// the shown page out of them.
    pub(super) fn shader_rows(&self, settings: &Settings) -> Vec<GridRow> {
        let g = &settings.game_graphics;
        // The pages in the order of SHADER_PAGES, each begun by its header: the install block first (Game Folder
        // is its gate), then the mods' own rows by what they change.
        let mut rows = self.shader_mod_rows(settings);
        rows.extend([
            GridRow { cells: vec![CellType::Header("Planet Surface")] },
            GridRow {
                cells: vec![CellType::Label("Planet Ground Tint".to_string()), CellType::BoolValue(g.ground_tint)],
            },
            GridRow {
                cells: vec![CellType::Label("  Tint Mode".to_string()), CellType::StringValue(tint_mode_name(g.ground_tint_mode).to_string())],
            },
        ]);
        if g.ground_tint_mode == TintMode::Fixed {
            rows.push(GridRow {
                cells: vec![CellType::Label("  Tint Colour".to_string()), CellType::StringValue(g.ground_tint_colour.clone())],
            });
        }
        rows.extend([
            percent("  Tint Strength %", u16::from(g.ground_tint_strength)),
            switch("Ground Detail", g.ground_detail),
            percent("  Detail Strength (%)", g.ground_detail_strength),
            GridRow { cells: vec![ground_tint_status(settings)] },
            GridRow { cells: vec![CellType::Header(CLOUDS_FOG)] },
            switch("Planet Clouds", g.planet_clouds),
            percent("  Cloud Strength %", u16::from(g.planet_clouds_strength)),
            switch("  Volumetric Clouds (costs FPS)", g.planet_clouds_volumetric),
            switch("  Cloud Shadows (costs FPS)", g.planet_cloud_shadows),
            percent("  Cloud Thickness (%)", g.planet_cloud_thickness),
            percent("  Cloud Edge Softness (%)", g.planet_cloud_softness),
            switch("Ground Fog", g.planet_fog),
            percent("  Fog Density (%)", g.planet_fog_density),
            GridRow {
                cells: vec![CellType::Label("  Fog Depth (m)".to_string()), CellType::StringValue(g.planet_fog_depth.to_string())],
            },
            percent("  Lamp Glow in Fog (%)", g.planet_lamp_glow),
            switch("Aurora", g.planet_aurora),
            percent("  Aurora Strength (%)", g.planet_aurora_strength),
            GridRow { cells: vec![planet_clouds_status(settings, &self.cloud_status)] },
        ]);
        // What the wind does at the planet stands under the clouds and under the dust: it moves both.
        if !self.weather_status.is_empty() {
            rows.push(GridRow { cells: vec![CellType::Info(self.weather_status.clone(), false)] });
        }
        rows.extend([
            GridRow { cells: vec![CellType::Header("Dust")] },
            switch("Wind-blown Dust", g.planet_dust),
            percent("  Dust Strength (%)", g.planet_dust_strength),
            percent("  Dust Height (%)", g.planet_dust_height),
            percent("  Dust Between Gusts (%)", g.planet_dust_steady),
            percent("  Sand Grains (%)", g.planet_dust_grains),
            GridRow {
                cells: vec![CellType::Label("  Dust Reach (km)".to_string()), CellType::StringValue(g.planet_dust_reach_km.to_string())],
            },
        ]);
        if !self.weather_status.is_empty() {
            rows.push(GridRow { cells: vec![CellType::Info(self.weather_status.clone(), false)] });
        }
        rows.extend([
            GridRow { cells: vec![CellType::Header("Light & Cockpit")] },
            GridRow { cells: vec![CellType::Header("Lighting")] },
            switch("Star Light Colour", g.star_light),
            percent("  Star Light Strength (%)", g.star_light_strength()),
            switch("  Witch Space Rainbow", g.star_light_rainbow),
            switch("Atmosphere in Analysis Mode", g.analysis_air),
            switch("Black Hole Lens and Disc", g.black_holes),
            GridRow { cells: vec![black_holes_status(settings, &self.black_hole_status)] },
            GridRow { cells: vec![CellType::Header("Cockpit")] },
            switch("Canopy Frost", g.planet_canopy_frost),
            percent("  Canopy Frost Strength (%)", g.planet_canopy_frost_strength),
            GridRow { cells: vec![CellType::Header("HUD")] },
            switch("HUD Colour", g.hud_colour),
        ]);
        for ((label, colour_label, fade_label), (_, part)) in HUD_PART_ROWS.iter().zip(g.hud_parts.list()) {
            rows.push(GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(part_look_name(part.look).to_string())] });
            if part.look == PartLook::Colour {
                rows.push(GridRow { cells: vec![CellType::Label(colour_label.to_string()), CellType::StringValue(part.colour_text())] });
                if part.fades() {
                    let way = FADE_WAYS[usize::from(part.fade_way == FadeWay::Up)];
                    rows.push(GridRow { cells: vec![CellType::Label(fade_label.to_string()), CellType::StringValue(way.to_string())] });
                }
            }
        }
        rows.extend([
            GridRow { cells: vec![CellType::Label("  Hue Shift (°)".to_string()), CellType::StringValue(g.hud_hue_shift.to_string())] },
            percent("  HUD Brightness (%)", g.hud_brightness),
            switch(ACCENT_LABELS[0], g.hud_keep_accents),
        ]);
        if g.hud_keep_accents {
            for (label, colour) in [(ACCENT_LABELS[1], &g.hud_marked_colour), (ACCENT_LABELS[2], &g.hud_active_colour), (ACCENT_LABELS[3], &g.hud_warning_colour)] {
                let shown = if colour.is_empty() { ACCENT_ELITE.to_string() } else { colour.clone() };
                rows.push(GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(shown)] });
            }
        }
        for ((label, colour_label, _), (_, gauge)) in GAUGE_ROWS.iter().zip(g.hud_gauges.list()) {
            rows.push(GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(gauge_look_name(gauge.look).to_string())] });
            if gauge.look == GaugeLook::Colour {
                rows.push(GridRow { cells: vec![CellType::Label(colour_label.to_string()), CellType::StringValue(gauge.shown())] });
            }
        }
        for (label, colour_label, on, colour) in [(HOLOGRAM_ROWS[0].0, HOLOGRAM_ROWS[0].1, g.hud_hologram, &g.hud_hologram_colour), (HOLOGRAM_ROWS[1].0, HOLOGRAM_ROWS[1].1, g.hud_target_hologram, &g.hud_target_hologram_colour)] {
            rows.push(switch(label, on));
            if on {
                rows.push(GridRow { cells: vec![CellType::Label(colour_label.to_string()), CellType::StringValue(colour.clone())] });
            }
        }
        rows.push(switch(SHIP_KIT_LABEL, g.hud_ship_kit));
        if g.hud_ship_kit {
            rows.push(GridRow { cells: vec![ship_kit_status(settings)] });
        }
        rows.extend(hud_status(settings).map(|cell| GridRow { cells: vec![cell] }));
        // The in-game info panel: its switch, then its colour and place as the HUD's parts have them.
        rows.push(GridRow { cells: vec![CellType::Header("Info Panel")] });
        rows.push(switch(INFO_PANEL, g.info_panel));
        if g.info_panel {
            let own = g.info_panel_colour.look == PartLook::Colour;
            rows.push(GridRow { cells: vec![CellType::Label(INFO_PANEL_ROWS[0].to_string()), CellType::StringValue(INFO_PANEL_LOOKS[usize::from(own)].to_string())] });
            if own {
                rows.push(GridRow { cells: vec![CellType::Label(INFO_PANEL_ROWS[1].to_string()), CellType::StringValue(g.info_panel_colour.colour_text())] });
                if g.info_panel_colour.fades() {
                    let way = FADE_WAYS[usize::from(g.info_panel_colour.fade_way == FadeWay::Up)];
                    rows.push(GridRow { cells: vec![CellType::Label(INFO_PANEL_ROWS[2].to_string()), CellType::StringValue(way.to_string())] });
                }
            }
            rows.extend([percent(INFO_PANEL_ROWS[3], u16::from(g.info_panel_x)), percent(INFO_PANEL_ROWS[4], u16::from(g.info_panel_y))]);
            let p = g.info_panel_parts;
            let shown = [p.mapping, p.life_signals, p.planet, p.planet_life, p.fuel_star, p.sample, p.undiscovered];
            for (i, (label, on)) in INFO_PANEL_PARTS.iter().zip(shown).enumerate() {
                rows.push(switch(label, on));
                if i == 1 && on {
                    let shows = LIFE_SHOWS[usize::from(p.life_shows == LifeShows::ValueRange)];
                    rows.push(GridRow { cells: vec![CellType::Label(LIFE_SHOWS_ROW.to_string()), CellType::StringValue(shows.to_string())] });
                }
            }
        }
        rows.push(GridRow { cells: vec![info_panel_status(settings)] });
        // The post effects: the anti-aliasing group is a page of its own, the other groups share Picture Effects.
        let list = g.post.list();
        for group in crate::post_effects::GROUPS {
            if group == crate::post_effects::AA {
                rows.push(GridRow { cells: vec![CellType::Header("Anti-Aliasing")] });
            } else {
                if group == crate::post_effects::GROUPS[1] {
                    rows.push(GridRow { cells: vec![CellType::Header(PICTURE_EFFECTS)] });
                }
                rows.push(GridRow { cells: vec![CellType::Header(group)] });
            }
            // The three anti-aliasing switches together, first the two used together (temporal, SMAA),
            // then sharpening, Deband last; the other groups stand in the shaders' order.
            if group == crate::post_effects::AA {
                rows.push(switch(crate::post_effects::TAA_LABEL, g.post.temporal_aa));
                rows.push(GridRow { cells: vec![taa_status(settings)] });
            }
            let mut effects: Vec<_> = crate::post_effects::EFFECTS.iter().zip(list).filter(|(e, _)| e.group == group).collect();
            effects.sort_by_key(|(e, _)| e.name == "deband");
            for (effect, (_, setting)) in effects {
                rows.push(switch(effect.label, setting.on));
                if effect.name == "smaa" {
                    rows.push(switch(crate::post_effects::DOWNSCALE_LABEL, g.post.supersampling_downscale));
                }
                if !setting.on {
                    continue;
                }
                if let Some(label) = effect.strength_label {
                    rows.push(percent(label, setting.strength));
                }
                let text = |label: &str, value: String| GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(value)] };
                match effect.name {
                    "lift_gamma_gain" => rows.extend([
                        text(crate::post_effects::LIFT_LABEL, crate::post_effects::rgb_text(g.post.lift)),
                        text(crate::post_effects::GAMMA_LABEL, crate::post_effects::rgb_text(g.post.gamma)),
                        text(crate::post_effects::GAIN_LABEL, crate::post_effects::rgb_text(g.post.gain)),
                    ]),
                    "daltonize" => rows.push(text(crate::post_effects::COLOUR_BLINDNESS_LABEL, g.post.colour_blindness.name().to_string())),
                    "white_balance" => rows.push(text(crate::post_effects::TEMPERATURE_LABEL, g.post.colour_temperature.to_string())),
                    _ => {}
                }
            }
        }
        rows
    }

    /// The Game Optimizations section: what makes the game faster.
    fn optimization_rows(&self, settings: &Settings) -> Vec<GridRow> {
        let g = &settings.game_graphics;
        let mut rows = Vec::new();
        // One DXVK setting in the game folder's dxvk.conf: only a game on DXVK reads it.
        let (dxvk_status, dxvk_warning) = self.dxvk_status.clone().unwrap_or_default();
        rows.extend([
            GridRow { cells: vec![CellType::Header(DXVK_GROUP)] },
            switch(crate::dxvk_config::LABEL, g.dxvk_cached_buffers),
            GridRow { cells: vec![CellType::Info(crate::dxvk_config::GAIN.to_string(), false)] },
            GridRow { cells: vec![CellType::Info(dxvk_status, dxvk_warning)] },
        ]);
        rows.extend([
            GridRow { cells: vec![CellType::Header(crate::thread_placement::GROUP)] },
            switch(crate::thread_placement::LABEL, g.thread_placement),
            GridRow { cells: vec![CellType::Info(crate::thread_placement::ABOUT.to_string(), false)] },
            GridRow { cells: vec![CellType::Info(crate::thread_placement::status(), false)] },
        ]);
        // The placing is done by EDCAS's 3DMigoto DLL: without the shader mods in the game folder the switch does nothing.
        if !mods_installed(settings) {
            rows.push(GridRow { cells: vec![CellType::Info("Needs the shader mods: install them in Shader Mods, Installation".to_string(), true)] });
        }
        rows
    }

    /// The Graphics Overrides section: the game's override file, its switch and folder, the draw distance (a file
    /// of its own beside it), then the override file's values by group.
    fn override_rows(&self, settings: &Settings) -> Vec<GridRow> {
        let g = &settings.game_graphics;
        let (status, warning) = self.graphics_status.clone().unwrap_or_default();
        let mut rows = vec![
            GridRow {
                cells: vec![CellType::Label("Manage Override File".to_string()), CellType::BoolValue(g.manage)],
            },
            GridRow {
                cells: vec![CellType::Label("Graphics Folder".to_string()), CellType::StringValue(g.folder.clone())],
            },
            GridRow { cells: vec![CellType::Info(status, warning)] },
            GridRow {
                cells: vec![
                    CellType::Label("Original File".to_string()),
                    CellType::Button("[ Restore Original File ]"),
                ],
            },
        ];
        // The draw distance lives in the game's Custom file beside the override file: its own switch, which works
        // without Manage. The owner, 2026-12-29: it is a graphics override for the player, not an optimization.
        let lod = g.options.get(game_graphics::DRAW_DISTANCE.id);
        let (lod_status, lod_warning) = self.draw_status.clone().unwrap_or_default();
        rows.extend([
            GridRow { cells: vec![CellType::Header(game_graphics::DRAW_DISTANCE.group)] },
            GridRow {
                cells: vec![
                    CellType::Label(game_graphics::DRAW_DISTANCE.label.to_string()),
                    CellType::BoolValue(lod.is_some_and(|c| c.enabled)),
                    CellType::StringValue(lod.map(|c| c.value.clone()).unwrap_or_default()),
                ],
            },
            GridRow { cells: vec![CellType::Info(lod_status, lod_warning)] },
        ]);
        let mut group = "";
        for o in game_graphics::OPTIONS {
            if o.group != group {
                group = o.group;
                rows.push(GridRow { cells: vec![CellType::Header(o.group)] });
            }
            let choice = g.options.get(o.id);
            rows.push(GridRow {
                cells: vec![
                    CellType::Label(o.label.to_string()),
                    CellType::BoolValue(choice.is_some_and(|c| c.enabled)),
                    CellType::StringValue(choice.map(|c| c.value.clone()).unwrap_or_default()),
                ],
            });
        }
        rows
    }

    fn cuppy_rows(&self, settings: &Settings) -> Vec<GridRow> {
        let c = settings.game_graphics.cuppy;
        let line = |cell: CellType| GridRow { cells: vec![cell] };
        let mut rows = vec![switch(CUPPY, c.enabled), line(cuppy_status(settings))];
        if cuppy_missing(settings).is_some() {
            rows.push(GridRow { cells: vec![CellType::Label(CUPPY_MODS.to_string()), CellType::Button(OPEN_MODS)] });
        }
        if c.enabled {
            rows.extend([
                line(CellType::Header("How It Talks")),
                choice(CUPPY_ROWS[0], CUPPY_TALKS[CUPPY_TALK_CHOICES.iter().position(|t| *t == c.talk).unwrap_or(0)]),
                line(cuppy_talk_status(c.talk)),
                choice(CUPPY_READING, CUPPY_READINGS[CUPPY_READING_CHOICES.iter().position(|r| *r == c.reading).unwrap_or(0)]),
                line(CellType::Header("What It Talks About")),
                switch(CUPPY_PLANETS, c.special_planets),
                switch(CUPPY_PLAY, c.play),
            ]);
            if c.play {
                rows.push(choice(CUPPY_TRADE, CUPPY_TRADES[CUPPY_TRADE_CHOICES.iter().position(|t| *t == c.trade).unwrap_or(0)]));
                rows.push(line(cuppy_knows(|r| &r.play)));
            }
            rows.push(switch(CUPPY_SIDE, c.side));
            if c.side {
                rows.push(line(cuppy_knows(|r| &r.side)));
            }
            rows.push(switch(CUPPY_LORE, c.lore));
            if c.lore {
                rows.push(line(cuppy_knows(|r| &r.lore)));
            }
            rows.extend([line(CellType::Header("Place and Size")), switch(CUPPY_IN_HUD, c.in_hud)]);
            if !c.in_hud {
                rows.extend([percent(CUPPY_ROWS[1], u16::from(c.x)), percent(CUPPY_ROWS[2], u16::from(c.y))]);
            }
            rows.push(percent(CUPPY_ROWS[3], c.size));
        }
        let memory = self.cuppy_memory();
        if c.enabled || memory.is_some() {
            rows.push(line(CellType::Header("What It Remembers")));
            let mut cells = vec![CellType::Label(CUPPY_MEMORY.to_string())];
            if memory.is_some() {
                cells.push(CellType::Button(if self.forget_armed() { "[ Really Forget? ]" } else { "[ Forget ]" }));
            }
            rows.push(GridRow { cells });
            let words = memory.map_or_else(|| "Nothing yet. It counts what you do together from here on, only on this computer".to_string(), |m| m.in_words());
            rows.push(line(CellType::Info(words, false)));
        }
        rows
    }

    pub(super) fn build_icon_grid(&self, settings: &Settings) -> Vec<GridRow> {
        let keys = self.get_icon_keys(settings);
        let icons: &HashMap<String, Icon> = match self.section {
            SettingsSection::Icons => &settings.icons,
            SettingsSection::Stars => &settings.stars,
            SettingsSection::Planets => &settings.planets,
            _ => &settings.icons,
        };

        keys.iter()
            .filter_map(|key| {
                icons.get(key).map(|icon| {
                    let mut cells = vec![CellType::Label(key.clone())];
                    if self.shows_symbol(key) {
                        cells.push(CellType::StringValue(icon.char.clone()));
                    }
                    cells.push(CellType::StringValue(icon.color.clone()));
                    cells.push(CellType::ToggleEnabled(icon.enabled));
                    GridRow { cells }
                })
            })
            .collect()
    }

    /// Whether an icon row of this section has a symbol to edit, before its colour; the
    /// rest are drawn as shapes and take only the colour.
    pub(super) fn shows_symbol(&self, key: &str) -> bool {
        self.section == SettingsSection::Icons && crate::settings::icons::shows_symbol(key)
    }

    /// The Installation page of the Shader Mods section: the buttons that fit what the
    /// game folder has, what the mods stand at, how the last job ended, and, outside Windows,
    /// the Steam launch option Proton needs.
    pub(super) fn shader_mod_rows(&self, settings: &Settings) -> Vec<GridRow> {
        use shader_mods::Status;
        let info = |text: String, warning: bool| GridRow { cells: vec![CellType::Info(text, warning)] };
        let mut rows = vec![
            GridRow { cells: vec![CellType::Header(INSTALLATION)] },
            GridRow { cells: vec![CellType::Label("Game Folder".to_string()), CellType::StringValue(settings.game_graphics.game_folder.clone())] },
        ];
        // Save Diagnostics is always there, also when the game folder is the problem: that is
        // when a tester most needs to send us the zip.
        let diagnostics = |cells: &mut Vec<CellType>| {
            cells.push(CellType::Button("[ Save Diagnostics ]"));
            if self.diagnostics_path.is_some() {
                cells.push(CellType::Button("[ Copy Path ]"));
            }
        };
        let found = crate::ground_tint::game_dir(settings);
        let not_found = found.is_none();
        match found.filter(|d| d.is_dir()) {
            None => {
                let mut cells = vec![CellType::Label("Shader Mods".to_string())];
                diagnostics(&mut cells);
                rows.push(GridRow { cells });
                let why = if not_found { "wasn't found next to the journal folder" } else { "doesn't exist" };
                rows.push(info(format!("⚠ The game folder {why} — set Game Folder above"), true));
            }
            Some(dir) => {
                let status = shader_mods::status(&dir, shader_mods::VERSION);
                let want = shader_mods::Wanted::of(&settings.game_graphics);
                let (buttons, text): (&[&'static str], String) = match &status {
                    Status::NotInstalled => (
                        &["[ Install ]"],
                        "Not installed — Install downloads 3DMigoto and sets up ground tint, clouds, ground fog and canopy frost".to_string(),
                    ),
                    Status::Installed { ground_tint: true, star_light } if *star_light == shader_mods::StarLightShaders::TOTAL => {
                        (&["[ Remove ]"], format!("✓ Installed (EDCAS {}) — the ground tint and the star light are ready", shader_mods::VERSION))
                    }
                    Status::Installed { ground_tint: true, star_light } if !want.star_light => (
                        &["[ Remove ]"],
                        format!(
                            "✓ Installed (EDCAS {}) — the ground tint is ready; star light: {star_light} of {} game shaders copied. Star Light Colour and Atmosphere in Analysis Mode are off, so the game is not asked for the rest",
                            shader_mods::VERSION,
                            shader_mods::StarLightShaders::TOTAL
                        ),
                    ),
                    Status::Installed { ground_tint: true, star_light } => (
                        &["[ Remove ]"],
                        format!(
                            "✓ Installed (EDCAS {}) — the ground tint is ready; star light: {star_light} of {} game shaders copied, the rest come as the game runs (space, then a planet with an atmosphere); EDCAS copies them when the game closes",
                            shader_mods::VERSION,
                            shader_mods::StarLightShaders::TOTAL
                        ),
                    ),
                    Status::Installed { ground_tint: false, .. } if !want.ground => (
                        &["[ Remove ]"],
                        "✓ Clouds, fog and frost are installed. Ground Tint, Ground Detail and the dust are off, so the game is not asked for its ground shaders".to_string(),
                    ),
                    Status::Installed { ground_tint: false, .. } => (
                        &["[ Remove ]"],
                        "✓ Clouds, fog and frost are installed. Ground tint: land on a planet once; EDCAS makes its ground shaders when the game closes, and they count from the next game start".to_string(),
                    ),
                    Status::UpdateAvailable { installed } => (
                        &["[ Update ]", "[ Remove ]"],
                        format!(
                            "Update available: installed {}, this EDCAS is {}",
                            installed.as_deref().map_or("by hand or unknown".to_string(), |v| format!("from EDCAS {v}")),
                            shader_mods::VERSION
                        ),
                    ),
                };
                // While a job of EDCAS's runs, the folder is half done (the version file comes last, so an
                // install in progress reads as one "by hand or unknown"): no buttons, which would only be
                // ignored, but what the job is doing (2026-11-19: "I neither can Update or Remove").
                let (buttons, text): (&[&'static str], String) = if self.shader_rx.is_some() {
                    (&[], format!("⏳ Working: {}", self.shader_step))
                } else if let Some(step) = shader_mods::auto_step() {
                    // The update the client runs by itself after a version change.
                    (&[], format!("⏳ Working: {step}…"))
                } else {
                    (buttons, text)
                };
                let damage = {
                    let mut cached = self.damage.borrow_mut();
                    match &*cached {
                        // Not while EDCAS's own job changes the folder: an install writes edcas.ini
                        // first and d3dx.ini's lines last, after the ground textures, and a check
                        // between them found "d3dx.ini no longer includes ShaderFixes\edcas.ini"
                        // (the owner, 2026-11-19: "the client complains that files have been moved").
                        _ if self.shader_rx.is_some() => Vec::new(),
                        Some((at, found)) if at.elapsed() < std::time::Duration::from_secs(5) => found.clone(),
                        _ => {
                            let found = shader_mods::damage(&dir);
                            // The warning goes to the log once each time it changes, so a
                            // diagnostics zip shows what Settings showed.
                            let before = cached.as_ref().map(|(_, f)| f.as_slice());
                            if !found.is_empty() && before != Some(found.as_slice()) {
                                warn!("Shader mods: Settings shows the 'another installer' warning: {}", found.join("; "));
                            }
                            *cached = Some((std::time::Instant::now(), found.clone()));
                            found
                        }
                    }
                };
                // An installed set whose 3DMigoto is an older build of EDCAS's: only a download
                // brings the new one, which Update is (the update the client runs by itself is not).
                let old_runtime = matches!(status, Status::Installed { .. }) && self.shader_rx.is_none() && shader_mods::auto_step().is_none() && {
                    let fresh = self.runtime_outdated.get().filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(5));
                    let (at, old) = fresh.unwrap_or_else(|| (std::time::Instant::now(), offers_new_runtime(&settings.game_graphics, &dir)));
                    self.runtime_outdated.set(Some((at, old)));
                    old
                };
                let mut cells = vec![CellType::Label("Shader Mods".to_string())];
                if !damage.is_empty() {
                    cells.push(CellType::Button("[ Repair ]"));
                }
                if old_runtime {
                    cells.push(CellType::Button("[ Update ]"));
                }
                cells.extend(buttons.iter().map(|b| CellType::Button(b)));
                diagnostics(&mut cells);
                rows.push(GridRow { cells });
                rows.push(info(text, false));
                if old_runtime {
                    rows.push(info("A newer 3DMigoto build is ready: it keeps the compiled shaders, so the game no longer compiles them at every start (30 to 50 s), it reads every line of EDHM's settings (EDHM's cockpit lighting needs it), and it can run the Temporal Anti-Aliasing (beta) and keeps it steady through fast turns, and it can draw your ship kit into the ship's hologram, moving parts included, and keeps it there through hyperspace jumps, and it tells Cuppy whether you can see it, so Cuppy saves what it has to say until you can. Press Update (close the game first on Windows).".to_string(), false));
                }
                if !damage.is_empty() {
                    rows.push(info("⚠ Another installer changed the game folder (most often EDHM's, or what EDHM left behind: uninstalling EDHM keeps its d3d11.dll). Press Repair (close the game first on Windows); EDCAS also repairs it by itself when the game closes.".to_string(), true));
                    rows.extend(damage.iter().map(|d| info(format!("   • {d}"), true)));
                }
            }
        }
        if let Some((message, warning)) = &self.shader_result {
            let prefix = if *warning { "" } else { "✓ " };
            rows.extend(message.lines().enumerate().map(|(i, l)| info(if i == 0 { format!("{prefix}{l}") } else { l.to_string() }, *warning)));
        }
        if cfg!(not(windows)) {
            rows.push(GridRow { cells: vec![CellType::Label("Steam Launch Option".to_string()), CellType::Button("[ Copy ]")] });
            rows.push(info(format!("Under Proton set this in Steam (game properties → Launch Options): {}", shader_mods::STEAM_LAUNCH_OPTION), false));
        }
        rows
    }
}

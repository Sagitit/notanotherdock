use super::*;
use Kind::*;

fn px(min: f32, max: f32) -> Kind {
    Slider { min, max, step: 1.0, unit: " px", decimals: 0 }
}

fn card(icon: &'static str, title: &'static str, switch: Option<&'static str>, sections: Vec<Section>) -> Card {
    Card { icon, title, switch, summary: String::new(), sections }
}

fn one(rows: Vec<Row>) -> Vec<Section> {
    vec![Section { header: None, rows }]
}

/// Each widget's width setting, and its size in the bar along the top.
const BAR_SIZES: [(&str, &str); 8] = [
    ("width:music", "bar:music"),
    ("width:weather", "bar:weather"),
    ("width:resources", "bar:resources"),
    ("width:stocks", "bar:stocks"),
    ("width:battery", "bar:battery"),
    ("width:steam", "bar:steam"),
    ("width:codex_usage", "bar:codex_usage"),
    ("width:claude_usage", "bar:claude_usage"),
];

impl View<'_> {
    pub(super) fn page(&self, page: usize) -> Page {
        match page {
            0 => self.appearance_page(),
            1 => self.behaviour_page(),
            2 => self.animations_page(),
            3 => self.clock_and_tray_page(),
            4 => self.quick_settings_page(),
            5 => self.widgets_page(),
            6 => self.search_page(),
            7 => self.profiles_page(),
            9 => self.wallpapers_page(),
            _ => self.about_page(),
        }
    }

    fn wallpapers_page(&self) -> Page {
        let page = crate::wallpapers::page();
        let none = |key: &'static str, title: &str, desc: &str| row(key, "\u{E91B}", title, desc, Note);
        let wall = |key: &'static str, wall: walls::Wall| row(key, "\u{E91B}", "", "", Wall(wall));
        let daily = self.get_bool("wp_daily");
        let mut top = Vec::new();
        // (No pictures and nothing to filter by: say why.)
        if page.empty.is_none() || !page.tab.is_empty() {
            top.push(wall("wp_hero", walls::Wall::Hero));
        }
        let (said, missing) = crate::wallpapers::adding();
        top.push(row("wp_own", "\u{E710}", "Your own picture", said, Button("Choose a file")));
        if missing.is_some() {
            top.push(row("wp_store", "\u{E719}", "Then choose the file again", "Opens Microsoft Store", Button("Open Store")));
        }
        top.push(row("wp_daily", "\u{E823}", "Change it by itself", "A different one every day", Toggle));
        if daily {
            top.push(row("wp_from", "\u{EB51}", "Pick from", "Saved means the ones with a heart", Choice(vec![("all".into(), "All".into()), ("saved".into(), "Saved".into())])));
        }
        let mut sections = vec![Section { header: None, rows: top }];
        // (The collections come first, so they stay put under the pointer when what's below changes.)
        if page.empty.is_none() || !page.tab.is_empty() {
            sections.push(Section { header: None, rows: vec![wall("wp_chips", walls::Wall::Chips(page.tabs))] });
        }
        if !page.new.is_empty() {
            sections.push(Section { header: Some("New since you last looked"), rows: vec![wall("wp_new", walls::Wall::Tiles(page.new))] });
        }
        let mut pictures = Vec::new();
        pictures.push(match page.empty {
            Some((title, desc)) => none("wp_all", title, desc),
            None => wall("wp_all", walls::Wall::Tiles(page.shown)),
        });
        sections.push(Section { header: None, rows: pictures });
        sections.push(Section { header: None, rows: vec![row("wp_clear", "\u{E74D}", "Kept on this PC", &page.disk, Button("Remove unused"))] });
        Page { cards: Vec::new(), sections }
    }

    fn appearance_page(&self) -> Page {
        let c = self.cfg;
        let mut backgrounds: Vec<(String, String)> = BACKGROUNDS.iter().filter(|b| !matches!(b.0, "light" | "dark")).map(|b| (b.0.to_string(), b.1.to_string())).collect();
        if self.get_choice("background") == "custom" {
            backgrounds.push(("custom".into(), "Custom".into()));
        }
        let freeform = c.effective_icon_style() == crate::gfx::IconStyle::Freeform;
        let glyphs = matches!(c.effective_icon_style(), crate::gfx::IconStyle::Mono | crate::gfx::IconStyle::Material);
        let mut icons = card(
            "\u{E71D}",
            "Icons",
            None,
            one(vec![
                row("icon_size", "\u{E71D}", "Icon size", "How big the app icons are", px(32.0, 96.0)),
                row("magnification", "\u{E71E}", "Magnification", "How much the icon under the mouse grows", Slider { min: 1.0, max: 3.0, step: 0.05, unit: "×", decimals: 2 }),
                row("magnify_range", "\u{E8A9}", "Magnification spread", "How many neighbouring icons grow with it", Slider { min: 1.0, max: 5.0, step: 0.25, unit: " icons", decimals: 2 }),
                row("icon_style", "\u{E7F7}", "Icon style", "How the tiles are drawn", Choice(crate::gfx::IconStyle::ALL.iter().map(|s| (s.1.to_string(), s.2.to_string())).collect())),
                Row { enabled: !freeform, ..row(
                    "icon_theme",
                    "\u{E793}",
                    "Icon theme",
                    "Set the background for icons with transparent edges. Full tiles keep their colours.",
                    Choice(vec![("auto".into(), "Follow Windows".into()), ("light".into(), "Light".into()), ("dark".into(), "Dark".into())]),
                ) },
                Row {
                    enabled: glyphs,
                    ..row(
                        "icon_tint",
                        "\u{E2B1}",
                        "Glyph colour",
                        "For Monochrome and Material You: plain, the Windows accent colour, or each app's own colour",
                        Choice(crate::gfx::IconTint::ALL.iter().map(|t| (t.1.to_string(), t.2.to_string())).collect()),
                    )
                },
                Row {
                    enabled: !freeform,
                    ..row(
                        "icon_shape",
                        "\u{E790}",
                        "Icon shape",
                        "Give every app icon the same outline",
                        Choice(crate::gfx::IconShape::ALL.iter().map(|s| (s.1.to_string(), s.2.to_string())).collect()),
                    )
                },
                row("show_labels", "\u{E8EC}", "Show app names", "Show the name above the icon under the mouse", Toggle),
                row("app_label_delay_ms", "\u{E823}", "App label delay", "Wait before showing an app name", Slider { min: 0.0, max: 3000.0, step: 50.0, unit: " ms", decimals: 0 }),
                row("show_widget_labels", "\u{E823}", "Show widget labels", "Show a label above the widget under the pointer", Toggle),
                row("widget_label_delay_ms", "\u{E823}", "Widget label delay", "Wait before showing a widget label", Slider { min: 0.0, max: 3000.0, step: 50.0, unit: " ms", decimals: 0 }),
            ]),
        );
        // Keep the preview strip and shape picker together with the size controls.
        icons.sections[0].rows.sort_by_key(|r| match r.key {
            "icon_style" => 0,
            "icon_size" => 1,
            "magnification" => 2,
            "magnify_range" => 3,
            "icon_shape" => 4,
            _ => 5,
        });
        let shape = if freeform { String::new() } else { format!(" · {}", self.shown(&icons.sections, "icon_shape")) };
        icons.summary = format!("{} · {}{shape}", self.shown(&icons.sections, "icon_size"), self.shown(&icons.sections, "icon_style"));
        let mut mark = card(
            "\u{E7C8}",
            "Running app mark",
            None,
            one(vec![
                row(
                    "indicator_style",
                    "\u{E7C8}",
                    "Running app mark",
                    "What shows under apps that are open",
                    Choice(vec![("dot".into(), "Dot".into()), ("line".into(), "Line".into()), ("none".into(), "None".into())]),
                ),
                Row {
                    enabled: self.get_choice("indicator_style") != "none",
                    ..row("indicator_color", "\u{E790}", "Mark colour", "", Choice(choices(&MARK_COLORS, &self.get_choice("indicator_color"))))
                },
            ]),
        );
        mark.summary = if self.get_choice("indicator_style") == "none" {
            "None".into()
        } else {
            format!("{} · {}", self.shown(&mark.sections, "indicator_style"), self.shown(&mark.sections, "indicator_color"))
        };
        let mut background = vec![Section {
            header: None,
            rows: vec![
                row("background", "\u{E771}", "Glass type", "Acrylic adds frost, Mica uses your wallpaper, and Liquid glass bends the view behind the dock.", Choice(backgrounds)),
                Row {
                    enabled: self.get_choice("background") != "custom",
                    ..row("glass_theme", "\u{E793}", "Color mode", "Applies to the dock, Settings and popups. Icons have their own theme.",
                        Choice(vec![("auto".into(), "Follow Windows".into()), ("light".into(), "Light".into()), ("dark".into(), "Dark".into())]))
                },
                Row {
                    enabled: c.appearance.background_blur && self.get_choice("background") != "liquid",
                    ..row("steady_blur", "\u{E7B3}", "Steady blur", "Not Another Dock draws the blur itself, so it never flickers to see-through", Toggle)
                },
                Row {
                    enabled: self.get_choice("background") == "liquid" || (c.appearance.background_blur && c.appearance.steady_blur),
                    ..row("show_in_recordings", "\u{E714}", "Show the dock in recordings", "Steady blur and Liquid glass hide the dock from screenshots and recordings. On: the dock shows, and its glass shows your wallpaper", Toggle)
                },
                Row {
                    enabled: self.get_choice("background") == "system" || c.appearance.background_color.trim().starts_with('#'),
                    ..row(
                        "background_opacity",
                        "\u{E706}",
                        "Background opacity",
                        "Lower lets more of what's behind the dock show through",
                        Slider { min: 0.0, max: 100.0, step: 1.0, unit: " %", decimals: 0 },
                    )
                },
            ],
        }];
        // Liquid glass: its pictures first, then its sliders with their own way back, then the
        // rest. What only the other glass types use is left out.
        if self.get_choice("background") == "liquid" {
            let pct = Slider { min: 0.0, max: 100.0, step: 1.0, unit: " %", decimals: 0 };
            let mut rest = std::mem::take(&mut background[0].rows);
            rest.retain(|r| !matches!(r.key, "steady_blur" | "background_opacity"));
            let mut types = rest.remove(0);
            if let Choice(options) = &mut types.kind {
                options.sort_by_key(|o| o.0 != "liquid");
            }
            background[0].rows.push(types);
            background.push(Section {
                header: Some("Liquid glass"),
                rows: vec![
                    row("liquid_bend", "\u{E7AD}", "Edge bending", "How strongly the glass bends what's behind its edges", Slider { min: 0.0, max: 40.0, step: 1.0, unit: " px", decimals: 0 }),
                    row("liquid_blur", "\u{E7B3}", "Blur", "0 = crystal clear", Slider { min: 0.0, max: 12.0, step: 0.2, unit: " px", decimals: 1 }),
                    row("liquid_dark", "\u{E706}", "Tint strength", "More tint makes names easier to read", Slider { min: 0.0, max: 80.0, step: 1.0, unit: " %", decimals: 0 }),
                    row("liquid_rim", "\u{E7E6}", "Edge highlight", "How bright the light along the edge is", pct),
                    row("liquid_follow", "\u{E8B0}", "Light follows the mouse", "A brighter spot on the dock's edge moves along with the pointer", Toggle),
                    row("liquid_vivid", "\u{E790}", "Colour boost", "How vivid things behind the glass look (1 = as they are)", Slider { min: 0.5, max: 2.5, step: 0.05, unit: "×", decimals: 2 }),
                    Row {
                        enabled: !c.appearance.liquid_as_made(),
                        ..row("liquid_reset", "\u{E777}", "Reset Liquid glass", "Puts only the five sliders above back to how they started", Button("Reset"))
                    },
                ],
            });
            rest.insert(1, row("top_bar", "\u{E737}", "Top bar", "A slim bar along the top of the screen, with menus, widgets, status and the clock", Toggle));
            background.push(Section { header: None, rows: rest });
        }
        let mut background = card("\u{E771}", "Background", None, background);
        background.summary = self.shown(&background.sections, "background");
        let mut shape = card(
            "\u{E81E}",
            "Shape & spacing",
            None,
            one(vec![
                row("corner_radius", "\u{E81E}", "Corner roundness", "", px(0.0, 40.0)),
                row("padding", "\u{E740}", "Dock thickness", "Space between the icons and the dock's edge", px(0.0, 30.0)),
                row("spacing", "\u{E7C4}", "Space between icons", "", px(0.0, 30.0)),
                row("pill_spacing", "\u{E7C4}", "Space between pills", "Set to 0 to join the dock sections", px(0.0, Config::MAX_PILL_SPACING)),
                row("dock_edge", "\u{E7C2}", "Dock position", "Left and right stack apps, compact widgets, clock and tray vertically.", Choice(vec![("bottom".into(),"Bottom".into()),("left".into(),"Left".into()),("right".into(),"Right".into())])),
                row("bottom_margin", "\u{E740}", "Edge gap", "Distance from the screen edge", px(0.0, 60.0)),
            ]),
        );
        shape.summary = format!("Corners {}", self.shown(&shape.sections, "corner_radius"));
        let mut cards = vec![icons, mark, background, shape];
        if c.bar() {
            let bar = &c.top_bar;
            let own = match std::path::Path::new(&bar.picture).file_name() {
                Some(name) if bar.icon == "picture" => format!("{}. A shape in one colour takes the colour of the bar's letters.", name.to_string_lossy()),
                _ => "A picture from your PC. PNG with a see-through background looks best.".into(),
            };
            let mut top = card(
                "\u{E737}",
                "Top bar",
                None,
                vec![
                    Section {
                        header: None,
                        rows: vec![
                            row("bar_style", "\u{E771}", "Style", "Clear shows your wallpaper as it is. Progressive blur fades out towards the lower edge.", Choice(vec![("clear".into(), "Clear".into()), ("blur".into(), "Blur".into()), ("progressive".into(), "Progressive blur".into()), ("solid".into(), "Solid".into())])),
                            row("bar_size", "\u{E740}", "Size", "Its height, and how big the words and pictures in it are", Choice(vec![("small".into(), "Small".into()), ("medium".into(), "Medium".into()), ("large".into(), "Large".into())])),
                        ],
                    },
                    Section {
                        header: Some("What it shows"),
                        rows: vec![
                            row("bar_icon", "\u{E8B9}", "Icon", "At the start of the bar. It opens the dock's menu.", Choice(vec![("dock".into(), "Not Another Dock".into()), ("windows".into(), "Windows".into()), ("picture".into(), "Your own".into())])),
                            Row {
                                enabled: bar.icon == "picture",
                                ..row("bar_picture", "\u{E8E5}", "Your own icon", &own, Button("Choose"))
                            },
                            row("bar_window_menu", "\u{E737}", "Window menu", "Your open windows, beside the app's name", Toggle),
                            row("bar_search", "\u{E721}", "Search button", "The magnifying glass. Your search shortcut works without it.", Toggle),
                            row("bar_date", "\u{E787}", "Date", "Beside the time", Toggle),
                            row("bar_language", "\u{F2B7}", "Keyboard language", "When Windows has two or more. Click it to switch.", Toggle),
                        ],
                    },
                    Section {
                        header: Some("Tips"),
                        rows: vec![row("bar_tips", "\u{E946}", "Arranging the bar", "Drag widgets and app icons in the bar to change their order. Drag an app icon down out of the bar to tuck it away behind the arrow. Right-click a widget for its size.", Note)],
                    },
                ],
            );
            top.summary = bar.style.clone();
            cards.push(top);
        }
        Page { cards, sections: Vec::new() }
    }

    fn behaviour_page(&self) -> Page {
        let c = self.cfg;
        let auto = c.behavior.auto_hide;
        let mut hiding = card(
            "\u{E7C4}",
            "Hiding",
            Some("auto_hide"),
            one(vec![
                row("auto_hide", "\u{E7C4}", "Automatically hide the dock", "Push the mouse to the bottom edge of the screen to bring it back", Toggle),
                Row { enabled: auto, ..row("smart_hide", "\u{E7C4}", "Only hide when a window is in the way", "When nothing covers the dock, it stays visible", Toggle) },
                Row {
                    enabled: auto,
                    ..row("auto_hide_delay_ms", "\u{E916}", "Hide delay", "How long to wait after the mouse leaves", Slider { min: 0.0, max: 2000.0, step: 50.0, unit: " ms", decimals: 0 })
                },
                row("reserve_space", "\u{E740}", "Keep maximized windows above the dock", "Reserve this edge and turn off automatic hiding", Toggle),
                row("hide_in_fullscreen", "\u{E740}", "Hide during full-screen apps", "Games and videos get the whole screen", Toggle),
            ]),
        );
        hiding.summary = match (auto, c.behavior.smart_hide) {
            (false, _) => "Always shown".into(),
            (true, true) => "Hides when a window is in the way".into(),
            (true, false) => "Hides when the mouse leaves".into(),
        };
        let mut apps = card(
            "\u{E890}",
            "Apps & previews",
            None,
            one(vec![
                row("show_running_apps", "\u{E71D}", "Show open apps that aren't pinned", "They appear after a divider", Toggle),
                row("drag_to_pin", "\u{E718}", "Drag to pin", "Drop a file, shortcut or app from Explorer, the desktop or Start onto the dock to keep it there", Toggle),
                row("recycle_bin", "\u{E74D}", "Recycle Bin", "At the end of the dock. Drop files on it to recycle them; right-click to empty it", Toggle),
                row("window_previews", "\u{E890}", "Window previews", "Rest the mouse on an open app to see each of its windows", Toggle),
                row("memory_only_previews", "\u{E72E}", "Keep previews in memory only", "Clear saved window images. Minimized previews may be missing after a restart.", Toggle),
                row("preview_title_size", "\u{E8D2}", "Preview title size", "How big window names are over the previews", Slider { min: 9.0, max: 20.0, step: 1.0, unit: " pt", decimals: 0 }),
                row("preview_title_bold", "\u{E8DD}", "Bold preview titles", "Window names over the previews in bold", Toggle),
                row("end_task", "\u{E733}", "End task", "In an open app's right-click menu: ends the app straight away, like the taskbar's", Toggle),
            ]),
        );
        apps.summary = Self::list(&[(c.behavior.show_running_apps, "Open apps shown"), (c.previews.window_previews, "Window previews")], "Pinned apps only");
        let mut starting = card(
            "\u{E7E8}",
            "Starting",
            if cfg!(feature = "store") { None } else { Some("startup") },
            one(if cfg!(feature = "store") {
                vec![row("store_startup", "\u{E7E8}", "Start with Windows", "Manage Not Another Dock in Windows Startup apps", Button("Open"))]
            } else { vec![
                row("startup", "\u{E7E8}", "Start with Windows", "Open Not Another Dock when you sign in", Toggle),
                Row {
                    enabled: self.startup,
                    ..row(
                        "startup_mode",
                        "\u{E945}",
                        "How it starts",
                        crate::startup::MODES.iter().find(|m| m.0 == crate::startup::mode()).map_or("", |m| m.3),
                        Choice(crate::startup::MODES.iter().map(|m| (m.0.to_string(), m.1.to_string())).collect()),
                    )
                },
                row(
                    "startup_tips",
                    "\u{E946}",
                    "About the ways to start",
                    "Normal starts with your other startup apps. Early starts first, without their wait. Service starts the dock the moment you sign in, before anything else. Early and Service may show a Windows prompt asking for your OK.",
                    Note,
                ),
            ] }),
        );
        starting.summary = if cfg!(feature = "store") {
            "Managed by Windows".into()
        } else if self.startup {
            format!("Starts with Windows · {}", self.shown(&starting.sections, "startup_mode"))
        } else {
            "Doesn't start with Windows".into()
        };
        let mut options = vec![("main".to_string(), "Main display".to_string()), ("all".to_string(), "All displays".to_string())];
        for (i, name) in self.displays.iter().enumerate() {
            options.push(((i + 1).to_string(), name.clone()));
        }
        let all = self.get_choice("display") == "all" && self.displays.len() > 1;
        let mut displays = card(
            "\u{E7F4}",
            "Displays",
            None,
            one(vec![
                row("display", "\u{E7F4}", "Show the dock on", "", Choice(options)),
                Row { enabled: all, ..row("only_this_display_apps", "\u{E7F4}", "Each dock shows only apps on its display", "With the dock on all displays", Toggle) },
            ]),
        );
        displays.summary = self.shown(&displays.sections, "display");
        let oled = Card {
            summary: "Drifts and dims so the dock can't burn into an OLED screen".into(),
            ..card(
                "\u{E706}",
                "OLED care",
                Some("oled_care"),
                one(vec![row(
                    "oled_care",
                    "\u{E706}",
                    "OLED care",
                    if self.cfg.glass().liquid && self.cfg.appearance.top_bar {
                        "The dock and the top bar drift a few pixels every couple of minutes and dim when you're away, so they can't burn into an OLED screen"
                    } else {
                        "The dock drifts a few pixels every couple of minutes and dims when you're away, so it can't burn into an OLED screen"
                    },
                    Toggle,
                )]),
            )
        };
        Page { cards: vec![hiding, apps, starting, displays, oled], sections: Vec::new() }
    }

    fn animations_page(&self) -> Page {
        let c = self.cfg;
        let reduce = c.animation.reduce_motion;
        let speed = Slider { min: 50.0, max: 200.0, step: 5.0, unit: " %", decimals: 0 };
        let effects = Card {
            summary: if reduce { "Reduced motion".into() } else { Self::list(&[(c.animation.magic_lamp, "Magic lamp"), (c.animation.bounce_on_launch, "Bounce")], "No effects") },
            ..card(
                "\u{E945}",
                "Effects",
                None,
                one(vec![
                    Row {
                        enabled: !reduce,
                        ..row("magic_lamp", "\u{E945}", "Magic-lamp minimize", "Windows pour into their dock icon when minimized, and back out when restored", Toggle)
                    },
                    Row {
                        enabled: !reduce && c.animation.magic_lamp,
                        ..row(
                            "lamp_style",
                            "\u{E945}",
                            "Minimize style",
                            "Scale: the window shrinks straight into its icon. Genie: it bends into a funnel and pours in",
                            Choice(vec![("scale".into(), "Scale".into()), ("genie".into(), "Genie".into())]),
                        )
                    },
                    Row { enabled: !reduce, ..row("bounce_on_launch", "\u{E768}", "Bounce when launching an app", "", Toggle) },
                    row("hover_glide", "\u{E7C2}", "Slide hover highlights", "Move the highlight between window previews, playback and tray controls", Toggle),
                    row("reduce_motion", "\u{E7B3}", "Reduce motion", "Short fades instead of big moves: pop-ups fade in place, no magic lamp, no bouncing", Toggle),
                ]),
            )
        };
        let mut speeds = card(
            "\u{EC4A}",
            "Speed",
            None,
            one(vec![
                row("anim_speed", "\u{EC4A}", "Overall speed", "Every animation at once. Higher is faster: 200 % takes half the time", speed.clone()),
                row("animation_ms", "\u{E916}", "Dock icons", "How long icons take to grow, slide and settle. Lower is snappier, 0 turns it off", Slider { min: 0.0, max: 400.0, step: 10.0, unit: " ms", decimals: 0 }),
                row("popup_speed", "\u{E8A7}", "Pop-ups", "Quick Settings, the calendar and menus opening and closing", speed.clone()),
                Row { enabled: !reduce && c.animation.magic_lamp, ..row("lamp_speed", "\u{E945}", "Magic lamp", "Windows minimizing into the dock and coming back", speed.clone()) },
                row("preview_speed", "\u{E890}", "Window previews", "Previews opening, closing and gliding between apps", speed),
            ]),
        );
        speeds.summary = format!("Overall {}", self.shown(&speeds.sections, "anim_speed"));
        Page { cards: vec![effects, speeds], sections: Vec::new() }
    }

    fn clock_and_tray_page(&self) -> Page {
        Page {
            cards: Vec::new(),
            sections: vec![
                Section {
                    header: None,
                    rows: vec![
                        row("status_area", "\u{E823}", "Show clock and tray icons", "Time, date, tray icons, network, sound and battery at the right end of the dock", Toggle),
                        row("native_tray_menus", "\u{E8FD}", "Use original tray menus", "Show all commands and submenus provided by each app. Turn off for glass menus.", Toggle),
                        row("clock_seconds", "\u{E916}", "Show seconds", "The clock shows seconds too", Toggle),
                        row("keyboard_language", "\u{F2B7}", "Show keyboard language", "Next to the clock, when Windows has two or more. Click it to switch.", Toggle),
                        row("stack_status_icons", "\u{E8A9}", "Stack network, sound and battery", "On a side dock, one above the other and bigger, instead of side by side", Toggle),
                        row("show_status_labels", "\u{E823}", "Show clock and tray labels", "Include Quick Settings and hidden icons", Toggle),
                        row("tip_delay_ms", "\u{E823}", "Label delay", "How long to rest the mouse on the clock or a tray icon before its label shows", Slider { min: 0.0, max: 2000.0, step: 50.0, unit: " ms", decimals: 0 }),
                        row("hide_taskbar", "\u{E7C4}", "Hide the Windows taskbar", "It comes back when you quit Not Another Dock", Toggle),
                    ],
                },
                Section {
                    header: Some("Tips"),
                    rows: vec![row(
                        "tips",
                        "\u{E946}",
                        "Using the clock and tray",
                        "Click the clock for notifications and the calendar. Click the network or volume icons for Quick Settings, or scroll over them to change the volume. Right-click either one for more.",
                        Note,
                    )],
                },
            ],
        }
    }

    fn quick_settings_page(&self) -> Page {
        let c = self.cfg;
        let bright = c.status.qs_brightness;
        let sound = c.status.qs_volume || c.status.qs_mic;
        Page {
            cards: Vec::new(),
            sections: vec![
                Section {
                    header: Some("Sliders"),
                    rows: vec![
                        row("qs_brightness", "\u{E706}", "Brightness", "For screens whose brightness can be set from Windows", Toggle),
                        Row { enabled: bright, ..row("qs_brightness_all", "\u{E7F4}", "A slider for every display", "Off: only the display Quick Settings opens on", Toggle) },
                        row("qs_volume", "\u{E995}", "Volume", "", Toggle),
                        row("qs_mic", "\u{E720}", "Microphone", "Its level; click its icon to mute it", Toggle),
                        Row { enabled: sound, ..row("qs_devices", "\u{E76C}", "Choose the sound device", "An arrow by the volume and microphone sliders to pick the speakers or microphone", Toggle) },
                    ],
                },
                Section {
                    header: Some("Bottom bar"),
                    rows: vec![row("qs_battery", "\u{EBA7}", "Battery", "On PCs with a battery", Toggle)],
                },
                Section {
                    header: Some("Tips"),
                    rows: vec![row(
                        "qs_tips",
                        "\u{E946}",
                        "Choosing the tiles",
                        if self.cfg.glass().liquid {
                            "Click Edit Controls at the bottom of Quick Settings to add or take away tiles. Drag a tile to move it."
                        } else {
                            "Click the pencil at the bottom of Quick Settings to add or take away tiles. Drag a tile to move it."
                        },
                        Note,
                    )],
                },
            ],
        }
    }

    /// The Clock card's cities: change, move or remove them, and look up another by name.
    fn clock_card(&self) -> Card {
        use crate::calendar::cities;
        let w = &self.cfg.widgets;
        let list = cities::chosen(w);
        let changing = cities::changing(w);
        let mut rows: Vec<Row> = list.iter().zip(super::CITY_ROWS).enumerate().map(|(i, ((name, _), key))| {
            let mut options = vec![("keep".to_string(), "Edit".to_string())];
            let mut offer = |on: bool, id: &str, words: &str| if on {
                options.push((id.into(), words.into()));
            };
            offer(i > 0, "up", "Move Left");
            offer(i + 1 < list.len(), "down", "Move Right");
            offer(true, "change", "Change City");
            offer(list.len() > 1, "remove", "Remove");
            row(key, "\u{E917}", name, "On the wide clock", Choice(options))
        }).collect();
        let search = cities::search_now();
        let room = changing.is_some() || list.len() < cities::MOST;
        let title = changing.map_or_else(|| "Add a city".to_string(), |i| format!("Change {}", list[i].0));
        let said = if !room {
            "Four is the most. Change or remove one first"
        } else if search.words.is_empty() {
            "Type its name and press Enter"
        } else if search.failed {
            "Couldn't look it up. Check the connection and try again"
        } else {
            match &search.found {
                None => "Looking\u{2026}",
                Some(f) if f.is_empty() => "No city by that name",
                Some(_) => "Pick the one you mean",
            }
        };
        rows.push(Row { enabled: room, ..row("clock_search", "\u{E721}", &title, said, Text("Type a city, like Amman")) });
        if room {
            let button = if changing.is_some() { "Use" } else { "Add" };
            rows.extend(search.found.iter().flatten().zip(super::CITY_HITS).map(|(f, key)| row(key, "\u{E707}", &f.city.0, &f.place, Button(button))));
        }
        let mut small = vec![(String::new(), "This PC".to_string())];
        small.extend(list.iter().map(|c| (cities::write(c), c.0.clone())));
        if let Some(c) = cities::small(w).filter(|c| !list.contains(c)) {
            small.push((w.clock_small_city.clone(), c.0));
        }
        rows.push(row("clock_small", "\u{E917}", "Small clock", "Which city's time the small clock shows", Choice(small)));
        Card {
            summary: list.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" \u{B7} "),
            ..card("\u{E917}", "Clock", None, one(rows))
        }
    }

    /// Where BatteryHub is, and the button to open or get it.
    fn hub_row(&self) -> Row {
        use crate::widgets::battery::{HUB_NOTE, Hub, hub};
        let (title, said, button) = match hub() {
            Hub::Running => ("BatteryHub", "Its alerts, icons and taskbar are set in its own menu", "Open"),
            Hub::Installed => ("BatteryHub is closed", HUB_NOTE, "Open"),
            Hub::Missing => ("Get BatteryHub", HUB_NOTE, "Get it"),
        };
        row("battery_hub_open", "\u{E946}", title, said, Button(button))
    }

    /// Each device: whether it's shown, and what it's called here.
    fn device_rows(&self) -> Vec<Row> {
        use crate::widgets::battery::{seen, shown};
        let w = &self.cfg.widgets;
        if !w.battery_hub {
            return Vec::new();
        }
        seen().iter().flat_map(|d| {
            let name = w.battery_names.get(&d.id).unwrap_or(&d.name);
            let how = if shown(d, w) { "Shown" } else { "Left out" };
            [
                row(super::device_key("battery_show", &d.id), "\u{E83F}", name, &format!("{how} \u{B7} {}%", d.percent), Toggle),
                row(super::device_key("battery_name", &d.id), "\u{E8AC}", &format!("Name for {}", d.name), "Only in the dock. Empty keeps its own", Text("Type a name")),
            ]
        }).collect()
    }

    fn widgets_page(&self) -> Page {
        let c = self.cfg;
        let width = |key: &'static str| if c.bar() {
            // In the bar along the top a widget has three sizes instead.
            row(BAR_SIZES.iter().find(|k| k.0 == key).map_or(key, |k| k.1), "\u{E9A6}", "Size in the top bar", "Small is just its picture, large shows all it has. Or right-click it in the bar.",
                Choice(vec![("small".into(), "Small".into()), ("medium".into(), "Medium".into()), ("large".into(), "Large".into())]))
        } else if c.layout.dock_edge.side() {
            row(key, "\u{E9A6}", "Detail", "Drag the top or bottom edge to change how much is shown.",
                Slider { min: 1., max: 3., step: 1., unit: "", decimals: 0 })
        } else {
            let (min, max) = super::width_ends(&key[6..]);
            row(key, "\u{E9A6}", "Width", "Or drag its outer edge on the dock. All the way left: Auto (fits what it shows)", Slider { min, max, step: 2.0, unit: " px", decimals: 0 })
        };
        let sub = |on: bool, r: Row| Row { enabled: on, ..r };
        let widget = |icon: &'static str, id: crate::widgets::WidgetId, switch: &'static str, summary: String, mut rows: Vec<Row>| {
            // One that's in the notification center can't be here as well: only its own settings.
            if !crate::widgets::elsewhere(c, id) {
                return Card { summary, ..card(icon, id.title(), Some(switch), one(rows)) };
            }
            for r in &mut rows {
                r.enabled = r.key != switch && !matches!(r.key.split_once(':'), Some(("width" | "bar", _)));
            }
            rows[0].desc = if crate::widgets::in_center(c, id) { "It's in the notification center. Remove it there to show it here" } else { "It's on the desktop. Right-click it there to move it back" }.into();
            Card { summary: "In the notification center".into(), ..card(icon, id.title(), None, one(rows)) }
        };
        use crate::widgets::WidgetId as W;
        let city = c.widgets.weather_city.trim();
        let unit = if c.widgets.weather_fahrenheit { "°F" } else { "°C" };
        let symbols = c.widgets.stocks_symbols.trim();
        Page {
            cards: vec![
                widget(
                    "\u{E8D6}",
                    W::Music,
                    "now_playing",
                    "The song from any music app".into(),
                    vec![
                        row("now_playing", "\u{E8D6}", "Show what's playing", "The song from any music app (Spotify, a browser, Apple Music…) on the dock", Toggle),
                        sub(c.widgets.now_playing, row("now_playing_art", "\u{EB9F}", "Album art", "The cover next to the song", Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_app_icon", "\u{ECAA}", "App logo", "A small logo of the app that's playing, on the cover", Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_controls", "\u{E768}", "Play buttons", "Previous, play/pause and next", Toggle)),
                        sub(c.widgets.now_playing && c.widgets.now_playing_controls, row("now_playing_volume", "\u{E767}", "Volume bar", "Adjust only the playing app when Windows exposes its audio session", Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_bar", "\u{E9D2}", "Progress bar", "A thin bar showing how far through the song it is", Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_paused", "\u{E769}", "Keep it when paused", "Off: it goes away when the music stops", Toggle)),
                        sub(c.widgets.now_playing, width("width:music")),
                    ],
                ),
                widget(
                    "\u{E9CA}",
                    W::Weather,
                    "weather",
                    format!("{} · {unit}", if city.is_empty() { "Where you are" } else { city }),
                    vec![
                        row("weather", "\u{E9CA}", "Show the weather", "The temperature and sky where you are", Toggle),
                        sub(c.widgets.weather, row("weather_city", "\u{E707}", "City", "Where to show the weather for", Text("Type a city, like London"))),
                        sub(c.widgets.weather, row("weather_fahrenheit", "\u{E9CA}", "Fahrenheit", "Off: Celsius", Toggle)),
                        sub(c.widgets.weather, width("width:weather")),
                    ],
                ),
                widget(
                    "\u{E9D9}",
                    W::Resources,
                    "resources",
                    Self::list(&[(c.widgets.resources_cpu, "Processor"), (c.widgets.resources_memory, "Memory"), (c.widgets.resources_gpu, "Graphics"), (c.widgets.resources_network, "Network")], "Nothing chosen"),
                    vec![
                        row("resources", "\u{E9D9}", "Show resources", "How busy your PC is", Toggle),
                        sub(c.widgets.resources, row("resources_cpu", "\u{E950}", "Processor", "CPU use", Toggle)),
                        sub(c.widgets.resources, row("resources_memory", "\u{E964}", "Memory", "How much memory is in use", Toggle)),
                        sub(c.widgets.resources, row("resources_gpu", "\u{E7F4}", "Graphics", "GPU use", Toggle)),
                        sub(c.widgets.resources, row("resources_network", "\u{E839}", "Network", "Download and upload speed", Toggle)),
                        sub(c.widgets.resources, width("width:resources")),
                    ],
                ),
                widget(
                    "\u{E9D2}",
                    W::Stocks,
                    "stocks",
                    if symbols.is_empty() { "No symbols yet".into() } else { symbols.to_string() },
                    vec![
                        row("stocks", "\u{E9D2}", "Show stocks", "Prices and how much they moved today", Toggle),
                        sub(c.widgets.stocks, row("stocks_symbols", "\u{E8EC}", "Symbols", "Separated by commas", Text("AAPL, MSFT"))),
                        sub(c.widgets.stocks, row("stocks_scroll", "\u{E895}", "Scroll by itself", "When they don't all fit, move on to the next every few seconds. Waits while the mouse is on it", Toggle)),
                        sub(c.widgets.stocks, width("width:stocks")),
                    ],
                ),
                widget(
                    "\u{E83F}",
                    W::Battery,
                    "battery_hub",
                    "Your wireless keyboard, mouse, headset and controller".into(),
                    vec![
                        row("battery_hub", "\u{E83F}", "Show device batteries", "Bluetooth devices, and others through the BatteryHub app", Toggle),
                        self.hub_row(),
                        sub(c.widgets.battery_hub, row("battery_hub_hidden", "\u{E7B3}", "Include devices hidden in BatteryHub", "Show them here even if BatteryHub keeps them out of the taskbar", Toggle)),
                        sub(c.widgets.battery_hub, row("battery_motion", "\u{E7B3}", "Battery animations", "Bubbles while charging and moving levels. Off, batteries stay still", Toggle)),
                        sub(c.widgets.battery_hub, width("width:battery")),
                    ].into_iter().chain(self.device_rows()).collect(),
                ),
                widget(
                    "\u{E896}",
                    W::Steam,
                    "steam_downloads",
                    "Only while something downloads".into(),
                    vec![
                        row("steam_downloads", "\u{E896}", "Show downloads", "Only while Steam or a browser downloads something", Toggle),
                        sub(c.widgets.steam_downloads, row("downloads_browsers", "\u{E774}", "Browser downloads", "Files coming into your Downloads folder. Off: Steam only", Toggle)),
                        sub(c.widgets.steam_downloads, width("width:steam")),
                    ],
                ),
                widget(
                    "\u{E943}",
                    W::CodexUsage,
                    "codex_usage",
                    "Rate limits for the ChatGPT account used by Codex CLI".into(),
                    vec![
                        row("codex_usage", "\u{E943}", "Show Codex usage", "Reads usage windows from your signed-in Codex CLI", Toggle),
                        row("codex_usage_setup", "\u{E897}", "Codex CLI setup", "Install Codex CLI and sign in with ChatGPT", Button("Open guide")),
                        sub(c.widgets.codex_usage, width("width:codex_usage")),
                    ],
                ),
                widget(
                    "\u{E9D9}",
                    W::ClaudeUsage,
                    "claude_usage",
                    "Rate limits for the Claude plan signed in on this PC".into(),
                    vec![
                        row("claude_usage", "\u{E9D9}", "Show Claude usage", "Reads your plan's usage from Claude, the Claude app or your Claude Code status line", Toggle),
                        sub(c.widgets.claude_usage, row("claude_usage_signin", "\u{E72E}", "Ask Claude with your sign-in", "Uses the Claude Code sign-in on this PC to ask Anthropic every 5 minutes. Off: local readings only", Toggle)),
                        row("claude_usage_setup", "\u{E897}", "Claude Code setup", "Configure the optional local status line helper", Button("Open guide")),
                        sub(c.widgets.claude_usage, width("width:claude_usage")),
                    ],
                ),
            ].into_iter().chain(c.glass().liquid.then(|| {
                // (The notification center only has widgets with liquid glass.)
                let links = c.widgets.calendar_links.trim();
                let failed = crate::calendar::links::failed();
                Card {
                    summary: if links.is_empty() { "Show your events in the notification center".into() } else if let [(i, why), ..] = failed[..] {
                        // (Which one, when there are more.)
                        if crate::calendar::links::split(links).len() > 1 { format!("Link {}: {why}", i + 1) } else { why.into() }
                    } else { "Your events, from your calendar link".into() },
                    ..card("\u{E787}", "Calendar", None, one(vec![
                        row("calendar_links", "\u{E71B}", "Private calendar link", "From Google Calendar or Outlook. It stays on this PC", Text("Paste the link (iCal)")),
                    ]))
                }
            })).chain((c.glass().liquid || crate::widgets::on_desktop(c, crate::cards::tile::Kind::Clock)).then(|| self.clock_card())).collect(),
            // (Liquid glass draws them its own way.)
            sections: c.widget_look().map(|_| Section {
                header: Some("Widget style"),
                rows: vec![row("widget_style", "\u{E790}", "Widget style", "How the widgets look in the dock, and what opens when you click one", Choice(crate::config::WidgetStyle::ALL.iter().map(|s| (s.1.to_string(), s.2.to_string())).collect()))],
            }).or_else(|| (!c.bar() && !c.layout.dock_edge.side()).then(|| Section {
                header: Some("Widget style"),
                rows: vec![row("liquid_widgets", "\u{E790}", "Widget style", "In colour, or see-through like the rest of the dock", Choice(vec![("color".into(), "Colour".into()), ("glass".into(), "Glass".into())]))],
            })).into_iter().chain([Section {
                header: Some("Tips"),
                rows: vec![
                    row(
                        "widgets_tips",
                        "\u{E946}",
                        "Moving and sizing widgets",
                        if c.bar() {
                            "Drag a widget along the top bar to move it. Click it for its details, right-click it for its size and options."
                        } else {
                            "Click a widget for its details. Drag it on the dock to move it to either side of the apps. Drag the outer edge on a bottom dock, or either end on a side dock to change detail. Right-click it for its options."
                        },
                        Note,
                    ),
                    row(
                        "widgets_tips2",
                        "\u{E946}",
                        "Using Now playing",
                        if c.widget_look().is_some() {
                            "Click the song for its cover and play buttons, then the cover to go to the app that's playing it. It works with any app that shows in Windows' own media controls."
                        } else {
                            "Click the song to go to the app that's playing it. It works with any app that shows in Windows' own media controls."
                        },
                        Note,
                    ),
                ],
            }]).collect(),
        }
    }

    fn search_page(&self) -> Page {
        let mut exclusions = vec![row("search_excluded_folders", "\u{E8B7}", "Exclude a folder",
            "Hide the folder and its contents from search and frequent items.", Button("Add folder"))];
        for path in &self.cfg.search.excluded_folders {
            let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
            exclusions.push(row("remove_exclusion", "\u{E8B7}", name, path, Button("Remove")));
        }
        Page { sections: Vec::new(), cards: vec![
            card("\u{E721}", "General", None, one(vec![
                row("search_shortcut", "\u{E765}", "Open dock search", "Win replaces Start when pressed alone", Choice(crate::search::SHORTCUTS.iter().map(|(k,v)| (k.to_string(),v.to_string())).collect())),
                row("search_limit", "\u{E8FD}", "Visible results", "Scroll for more. Best match appears closest to the dock", Slider { min: 1.0, max: 15.0, step: 1.0, unit: "", decimals: 0 }),
                row("search_mode", "\u{E7F4}", "Search placement", "Keep side pills, hide them, or float above the desktop", Choice(vec![("dock".into(),"Replace app strip".into()),("whole".into(),"Hide side pills".into()),("floating".into(),"Floating".into())])),
                row("search_app_icons", "\u{E71D}", "Show result icons", "Show app, tool and file icons and cached photo previews", Toggle),
                row("search_learning", "\u{E9D9}", "Learn from app launches", "Prioritize apps opened from Search. Scores stay on this PC.", Toggle),
                row("search_file_learning", "\u{E8B7}", "Learn from files and folders", "Remember local paths opened from Search, encrypted for your Windows account", Toggle),
                row("search_frequent", "\u{E823}", "Show frequent items", "Show up to five items from enabled learning sources before you type", Toggle),
                row("search_reset_learning", "\u{E74D}", "Clear app history", "Reset app rankings", Button("Clear")),
                row("search_reset_files", "\u{E74D}", "Clear file and folder history", "Forget saved paths and rankings without deleting your files", Button("Clear")),
            ])),
            card("\u{E8B7}", "Sources", None, one(vec![
                row("search_apps", "\u{E71D}", "Apps", "Installed desktop and Store apps", Toggle),
                row("search_settings", "\u{E713}", "Windows Settings", "Find settings and power commands such as restart or shutdown", Toggle),
                row("search_index", "\u{E8B7}", "Indexing options", "Choose indexed folders and file types or rebuild the Windows index", Button("Manage")),
                row("search_catalog", "\u{E72C}", "App index", "Refresh installed apps for dock search", Button("Refresh")),
                row("search_work", "\u{E753}", "OneDrive and SharePoint", "Search synced names, or type work budget for synced results and Microsoft 365 online.", Toggle),
                row("search_sync_folder", "\u{E8B7}", "Extra sync folder", "Optional. Paste a local folder path from Explorer if a library is missing.", Text("Automatic detection")),
                row("search_files", "\u{E8B7}", "Files and folders", "Search names in the Windows index", Toggle),
                row("search_contents", "\u{E8A5}", "File contents", "Include text from indexed documents", Toggle),
            ])),
            card("\u{E8B7}", "Excluded folders", None, one(exclusions)),
            card("\u{E710}", "Add-ons", None, one(vec![
                row("search_calculator", "\u{E8EF}", "Calculator", "Try 12 * (5 + 2). Press Enter to copy the answer.", Toggle),
                row("search_units", "\u{E8CB}", "Unit converter", "Try 10 km to mi, 72 f to c or 5 kg to lb.", Toggle),
                row("search_custom", "\u{E943}", "Custom shortcuts", "Open a web search only when you choose its result.", Toggle),
                row("addon_folder", "\u{E8B7}", "Manage add-ons", "Add or remove shortcut JSON files here. Changes apply the next time search opens.", Button("Open folder")),
            ])),
            card("\u{E774}", "Shortcuts", None, one(vec![
                row("addon_name", "\u{E8D2}", "Name", "Shown in results", Text("Example: Wikipedia")),
                row("addon_keyword", "\u{E765}", "Keyword", "Type the keyword and a space before your search.", Text("wiki")),
                row("addon_url", "\u{E774}", "HTTPS address", "Use {query} where the search text belongs.", Text("https://example.org/?q={query}")),
                row("addon_create", "\u{E710}", "Create add-on", "Save a shareable JSON file in your add-ons folder.", Button("Create")),
            ])),
        ]}
    }

    fn profiles_page(&self) -> Page {
        Page { cards: Vec::new(), sections: vec![
            Section { header: Some("Desktop profiles"), rows: vec![
                row("save_profile", "\u{E74E}", "Save a profile", "Name this layout, appearance, widget setup and set of pins", Button("Save as")),
                row("load_profile", "\u{E8E5}", "Switch profile", "Keep your current search, privacy and Windows taskbar settings", Button("Choose")),
            ]},
            Section { header: Some("Layout presets"), rows: vec![
                row("preset_compact", "\u{E8A0}", "Compact", "Bottom edge, small icons and close spacing", Button("Apply")),
                row("preset_focus", "\u{E7B3}", "Focus", "Hide the bottom dock until you reach the edge", Button("Apply")),
                row("preset_side", "\u{E700}", "Left rail", "Keep the dock visible along the left edge", Button("Apply")),
            ]},
            Section { header: Some("Settings and pins"), rows: vec![
                row("back_up", "\u{E74E}", "Back up now", "Keep a dated copy on this PC", Button("Back up")),
                row("recover_backup", "\u{E777}", "Restore backup", "A backup is also made before applying any profile, preset or import", Button("Restore")),
                row("export_settings", "\u{E898}", "Export settings", "Includes personal paths and launch arguments. Keep the file private.", Button("Export")),
                row("import_settings", "\u{E896}", "Import settings", "Choose a trusted export or a full config.json", Button("Import")),
            ]},
        ]}
    }

    fn about_page(&self) -> Page {
        Page {
            cards: Vec::new(),
            sections: vec![
                Section {
                    header: None,
                    rows: vec![row("about", "\u{E946}", &format!("Not Another Dock {}", env!("CARGO_PKG_VERSION")), "A lightweight dock for Windows", Note)],
                },
                Section {
                    header: Some("Updates"),
                    rows: if cfg!(feature = "store") {
                        vec![row("store_updates", "\u{E896}", "Microsoft Store updates", "Manage Not Another Dock updates in the Microsoft Store", Note)]
                    } else { vec![
                        row(
                            "auto_update",
                            "\u{E896}",
                            "Automatic updates",
                            "Download updates in the background and install them when you're away",
                            Toggle,
                        ),
                        row("check_update", "\u{E895}", "Check for updates", &crate::update::status_text(), Button("Check now")),
                    ] },
                },
                Section {
                    header: Some("Diagnostics"),
                    rows: {
                        use crate::diagnostics::Delivery;
                        let (recording, has_report, delivery) = crate::diagnostics::status();
                        let can_send = crate::diagnostics::delivery_available();
                        let report_status = match delivery {
                            Delivery::Sending => "Sending the support log…",
                            Delivery::Partial => "Part of the report was sent. Remaining events are queued for retry.",
                            Delivery::Sent => "Last batch sent to the private GitHub inbox.",
                            Delivery::Failed => "Delivery could not be confirmed. The dock will retry automatically.",
                            Delivery::Idle => "Review the report before sharing it.",
                        };
                        let (description, button) = match (can_send, recording) {
                            (true, true) => ("Automatically reports detected problems, memory usage and a random session ID. Stays on until you turn it off.", "Turn off"),
                            (true, false) => ("Send versions, events, memory, errors, crash locations and a random session ID to a private GitHub inbox. No screenshots or typed text.", "Opt in"),
                            (false, true) => ("Recording. Reproduce the issue in Not Another Dock.", "Stop"),
                            (false, false) => ("Start a local support log. It is cleared when Not Another Dock quits.", "Start"),
                        };
                        let mut rows = vec![
                            row("diagnostics_record", "\u{E9D9}",
                                if can_send { "Send diagnostics automatically" } else { "Record diagnostics" },
                                description, Button(button)),
                            Row {
                                enabled: has_report,
                                ..row("diagnostics_copy", "\u{E8C8}", "Copy support log", report_status, Button("Copy"))
                            },
                        ];
                        if !can_send {
                            rows.push(Row {
                                enabled: recording,
                                ..row("diagnostics_discard", "\u{E74D}", "Discard recording", "Clear the current recording without sending a report.", Button("Discard"))
                            });
                        }
                        rows
                    },
                },
                Section {
                    header: Some("More"),
                    rows: vec![
                        row("setup", "\u{E8FC}", "Run setup again", "The short guide from the first start: look, taskbar and extras", Button("Open")),
                        row("open_file", "\u{E8E5}", "Settings file", "Every option, including your pinned apps, is in config.json", Button("Open")),
                        row("quit", "\u{E7E8}", "Quit Not Another Dock", "The Windows taskbar comes back", Button("Quit")),
                    ],
                },
            ],
        }
    }
}

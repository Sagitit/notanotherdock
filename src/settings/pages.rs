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

thread_local! {
    /// The part whose Liquid glass the sliders set (Settings' own, not saved).
    static GLASS_PART: std::cell::Cell<&'static str> = const { std::cell::Cell::new("dock") };
}

pub(super) fn glass_part() -> &'static str {
    GLASS_PART.get()
}

pub(super) fn set_glass_part(part: &str) {
    if let Some(p) = ["dock", "menu", "search", "control_center", "notification_center", "widgets"].iter().find(|p| **p == part) {
        GLASS_PART.set(p);
    }
}

/// The parts (`material::Part::key`) a picked one stands for.
pub(super) fn part_keys(part: &'static str) -> Vec<&'static str> {
    use crate::material::Part;
    if part == "widgets" { [Part::Panel, Part::TopBar, Part::Desktop].iter().map(|p| p.key()).collect() } else { vec![part] }
}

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
        top.push(row("wp_own", "\u{E710}", crate::lang::t("Your own picture"), said, Button(crate::lang::t("Choose a file"))));
        if missing.is_some() {
            top.push(row("wp_store", "\u{E719}", crate::lang::t("Then choose the file again"), crate::lang::t("Opens Microsoft Store"), Button(crate::lang::t("Open Store"))));
        }
        top.push(row("wp_daily", "\u{E823}", crate::lang::t("Change it by itself"), crate::lang::t("A different one every day"), Toggle));
        if daily {
            top.push(row("wp_from", "\u{EB51}", crate::lang::t("Pick from"), crate::lang::t("Saved means the ones with a heart"), Choice(vec![("all".into(), crate::lang::t("All").into()), ("saved".into(), crate::lang::t("Saved").into())])));
        }
        let mut sections = vec![Section { header: None, rows: top }];
        // (The collections come first, so they stay put under the pointer when what's below changes.)
        if page.empty.is_none() || !page.tab.is_empty() {
            sections.push(Section { header: None, rows: vec![wall("wp_chips", walls::Wall::Chips(page.tabs))] });
        }
        if !page.new.is_empty() {
            sections.push(Section { header: Some(crate::lang::t("New since you last looked")), rows: vec![wall("wp_new", walls::Wall::Tiles(page.new))] });
        }
        // (Nothing under the new ones when they are all there is.)
        let pictures = match page.empty {
            Some((title, desc)) => Some(none("wp_all", title, desc)),
            None => (!page.shown.is_empty()).then(|| wall("wp_all", walls::Wall::Tiles(page.shown))),
        };
        if let Some(pictures) = pictures {
            sections.push(Section { header: None, rows: vec![pictures] });
        }
        sections.push(Section { header: None, rows: vec![row("wp_clear", "\u{E74D}", crate::lang::t("Kept on this PC"), &page.disk, Button(crate::lang::t("Remove unused")))] });
        Page { cards: Vec::new(), sections }
    }

    fn appearance_page(&self) -> Page {
        let c = self.cfg;
        let mut backgrounds: Vec<(String, String)> = BACKGROUNDS.iter().filter(|b| !matches!(b.0, "light" | "dark")).map(|b| (b.0.to_string(), crate::lang::t(b.1).to_string())).collect();
        if self.get_choice("background") == "custom" {
            backgrounds.push(("custom".into(), crate::lang::t("Custom").into()));
        }
        let freeform = c.effective_icon_style() == crate::gfx::IconStyle::Freeform;
        let glyphs = matches!(c.effective_icon_style(), crate::gfx::IconStyle::Mono | crate::gfx::IconStyle::Material);
        let mut icons = card(
            "\u{E71D}",
            crate::lang::t("Icons"),
            None,
            one(vec![
                row("icon_size", "\u{E71D}", crate::lang::t("Icon size"), crate::lang::t("How big the app icons are"), px(32.0, 96.0)),
                row("magnification", "\u{E71E}", crate::lang::t("Magnification"), crate::lang::t("How much the icon under the mouse grows"), Slider { min: 1.0, max: 3.0, step: 0.05, unit: "×", decimals: 2 }),
                row("magnify_range", "\u{E8A9}", crate::lang::t("Magnification spread"), crate::lang::t("How many neighbouring icons grow with it"), Slider { min: 1.0, max: 5.0, step: 0.25, unit: crate::lang::t(" icons"), decimals: 2 }),
                row("icon_style", "\u{E7F7}", crate::lang::t("Icon style"), crate::lang::t("How the tiles are drawn"), Choice(crate::gfx::IconStyle::ALL.iter().map(|s| (s.1.to_string(), crate::lang::t(s.2).to_string())).collect())),
                Row { enabled: !freeform, ..row(
                    "icon_theme",
                    "\u{E793}",
                    crate::lang::t("Icon theme"),
                    crate::lang::t("Set the background for icons with transparent edges. Full tiles keep their colours."),
                    Choice(vec![("auto".into(), crate::lang::t("Follow Windows").into()), ("light".into(), crate::lang::t("Light").into()), ("dark".into(), crate::lang::t("Dark").into())]),
                ) },
                Row {
                    enabled: glyphs,
                    ..row(
                        "icon_tint",
                        "\u{E2B1}",
                        crate::lang::t("Glyph colour"),
                        crate::lang::t("For Monochrome and Material You: plain, the Windows accent colour, or each app's own colour"),
                        Choice(crate::gfx::IconTint::ALL.iter().map(|s| (s.1.to_string(), crate::lang::t(s.2).to_string())).collect()),
                    )
                },
                Row {
                    enabled: !freeform,
                    ..row(
                        "icon_shape",
                        "\u{E790}",
                        crate::lang::t("Icon shape"),
                        crate::lang::t("Give every app icon the same outline"),
                        Choice(crate::gfx::IconShape::ALL.iter().map(|s| (s.1.to_string(), crate::lang::t(s.2).to_string())).collect()),
                    )
                },
                row("show_labels", "\u{E8EC}", crate::lang::t("Show app names"), crate::lang::t("Show the name above the icon under the mouse"), Toggle),
                row("app_label_delay_ms", "\u{E823}", crate::lang::t("App label delay"), crate::lang::t("Wait before showing an app name"), Slider { min: 0.0, max: 3000.0, step: 50.0, unit: " ms", decimals: 0 }),
                row("show_widget_labels", "\u{E823}", crate::lang::t("Show widget labels"), crate::lang::t("Show a label above the widget under the pointer"), Toggle),
                row("widget_label_delay_ms", "\u{E823}", crate::lang::t("Widget label delay"), crate::lang::t("Wait before showing a widget label"), Slider { min: 0.0, max: 3000.0, step: 50.0, unit: " ms", decimals: 0 }),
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
            crate::lang::t("Running app mark"),
            None,
            one(vec![
                row(
                    "indicator_style",
                    "\u{E7C8}",
                    crate::lang::t("Running app mark"),
                    crate::lang::t("What shows under apps that are open"),
                    Choice(vec![("dot".into(), crate::lang::t("Dot").into()), ("line".into(), crate::lang::t("Line").into()), ("none".into(), crate::lang::t("None").into())]),
                ),
                Row {
                    enabled: self.get_choice("indicator_style") != "none",
                    ..row("indicator_color", "\u{E790}", crate::lang::t("Mark colour"), "", Choice(choices(&MARK_COLORS, &self.get_choice("indicator_color"))))
                },
            ]),
        );
        mark.summary = if self.get_choice("indicator_style") == "none" {
            crate::lang::t("None").into()
        } else {
            format!("{} · {}", self.shown(&mark.sections, "indicator_style"), self.shown(&mark.sections, "indicator_color"))
        };
        let mut background = vec![Section {
            header: None,
            rows: vec![
                row("background", "\u{E771}", crate::lang::t("Glass type"), crate::lang::t("Acrylic adds frost, Mica uses your wallpaper, and Liquid glass bends the view behind the dock."), Choice(backgrounds)),
                Row {
                    enabled: self.get_choice("background") != "custom",
                    ..row("glass_theme", "\u{E793}", crate::lang::t("Color mode"), crate::lang::t("Applies to the dock, Settings and popups. Icons have their own theme."),
                        Choice(vec![("auto".into(), crate::lang::t("Follow Windows").into()), ("light".into(), crate::lang::t("Light").into()), ("dark".into(), crate::lang::t("Dark").into())]))
                },
                Row {
                    enabled: c.appearance.background_blur && self.get_choice("background") != "liquid",
                    ..row("steady_blur", "\u{E7B3}", crate::lang::t("Steady blur"), crate::lang::t("Not Another Dock draws the blur itself, so it never flickers to see-through"), Toggle)
                },
                Row {
                    enabled: self.get_choice("background") == "liquid" || (c.appearance.background_blur && c.appearance.steady_blur),
                    ..row("show_in_recordings", "\u{E714}", crate::lang::t("Show the dock in recordings"), crate::lang::t("Steady blur and Liquid glass hide the dock from screenshots and recordings. On: the dock shows, and its glass shows your wallpaper"), Toggle)
                },
                Row {
                    enabled: self.get_choice("background") == "system" || c.appearance.background_color.trim().starts_with('#'),
                    ..row(
                        "background_opacity",
                        "\u{E706}",
                        crate::lang::t("Background opacity"),
                        crate::lang::t("Lower lets more of what's behind the dock show through"),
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
            // With "Same glass everywhere" off, the sliders set the part picked above them. (The
            // dock's are the settings' own, which the others follow until they're changed.)
            let part = (!c.appearance.liquid_same).then(glass_part).filter(|p| *p != "dock");
            let key = |setting: &'static str| part.map_or(setting, |p| device_key(setting, p));
            let mut rows = vec![row("liquid_same", "\u{E8EE}", crate::lang::t("Same glass everywhere"), crate::lang::t("Off: menus, search and the rest can each look their own way"), Toggle)];
            if !c.appearance.liquid_same {
                let parts = [("dock", crate::lang::t("Dock")), ("menu", crate::lang::t("Menus")), ("search", crate::lang::t("Search")), ("control_center", crate::lang::t("Quick settings")), ("notification_center", crate::lang::t("Notification Center")), ("widgets", crate::lang::t("Widgets"))];
                rows.push(row("liquid_part", "\u{E7C4}", crate::lang::t("Change the glass of"), crate::lang::t("Widgets are their pop-ups, the top bar and those on the desktop"), Choice(parts.iter().map(|p| (p.0.to_string(), p.1.to_string())).collect())));
            }
            rows.extend([
                row(key("liquid_bend"), "\u{E7AD}", crate::lang::t("Edge bending"), crate::lang::t("How strongly the glass bends what's behind its edges"), Slider { min: 0.0, max: 40.0, step: 1.0, unit: " px", decimals: 0 }),
                row(key("liquid_blur"), "\u{E7B3}", crate::lang::t("Blur"), crate::lang::t("0 = crystal clear"), Slider { min: 0.0, max: 12.0, step: 0.2, unit: " px", decimals: 1 }),
                row(key("liquid_dark"), "\u{E706}", crate::lang::t("Tint strength"), crate::lang::t("More tint makes names easier to read"), Slider { min: 0.0, max: 80.0, step: 1.0, unit: " %", decimals: 0 }),
                row(key("liquid_rim"), "\u{E7E6}", crate::lang::t("Edge highlight"), crate::lang::t("How bright the light along the edge is"), pct),
            ]);
            if part.is_none() {
                rows.push(row("liquid_follow", "\u{E8B0}", crate::lang::t("Light follows the mouse"), crate::lang::t("A brighter spot on the dock's edge moves along with the pointer"), Toggle));
            }
            rows.push(row(key("liquid_vivid"), "\u{E790}", crate::lang::t("Colour boost"), crate::lang::t("How vivid things behind the glass look (1 = as they are)"), Slider { min: 0.5, max: 2.5, step: 0.05, unit: "×", decimals: 2 }));
            rows.push(match part {
                Some(p) => Row {
                    enabled: part_keys(p).iter().any(|k| c.appearance.liquid_parts.contains_key(*k)),
                    ..row("liquid_match", "\u{E777}", crate::lang::t("Match the dock"), crate::lang::t("This one looks like the dock's glass again"), Button(crate::lang::t("Match")))
                },
                None => Row {
                    enabled: !c.appearance.liquid_as_made(),
                    ..row("liquid_reset", "\u{E777}", crate::lang::t("Reset Liquid glass"), crate::lang::t("Puts only the five sliders above back to how they started"), Button(crate::lang::t("Reset")))
                },
            });
            background.push(Section { header: Some(crate::lang::t("Liquid glass")), rows });
            rest.insert(1, row("top_bar", "\u{E737}", crate::lang::t("Top bar"), crate::lang::t("A slim bar along the top of the screen, with menus, widgets, status and the clock"), Toggle));
            background.push(Section { header: None, rows: rest });
        }
        let mut background = card("\u{E771}", crate::lang::t("Background"), None, background);
        background.summary = self.shown(&background.sections, "background");
        let mut shape = card(
            "\u{E81E}",
            crate::lang::t("Shape & spacing"),
            None,
            one(vec![
                row("corner_radius", "\u{E81E}", crate::lang::t("Corner roundness"), "", px(0.0, 40.0)),
                row("padding", "\u{E740}", crate::lang::t("Dock thickness"), crate::lang::t("Space between the icons and the dock's edge"), px(0.0, 30.0)),
                row("spacing", "\u{E7C4}", crate::lang::t("Space between icons"), "", px(0.0, 30.0)),
                row("pill_spacing", "\u{E7C4}", crate::lang::t("Space between pills"), crate::lang::t("Set to 0 to join the dock sections"), px(0.0, Config::MAX_PILL_SPACING)),
                row("dock_edge", "\u{E7C2}", crate::lang::t("Dock position"), crate::lang::t("Left and right stack apps, compact widgets, clock and tray vertically."), Choice(vec![("bottom".into(),crate::lang::t("Bottom").into()),("left".into(),crate::lang::t("Left").into()),("right".into(),crate::lang::t("Right").into())])),
                row("bottom_margin", "\u{E740}", crate::lang::t("Edge gap"), crate::lang::t("Distance from the screen edge"), px(0.0, 60.0)),
            ]),
        );
        shape.summary = crate::lang::tf("Corners {}", &[&(self.shown(&shape.sections, "corner_radius"))]);
        let mut cards = vec![icons, mark, background, shape];
        if c.bar() {
            let bar = &c.top_bar;
            let own = match std::path::Path::new(&bar.picture).file_name() {
                Some(name) if bar.icon == "picture" => crate::lang::tf("{}. A shape in one colour takes the colour of the bar's letters.", &[&(name.to_string_lossy())]),
                _ => crate::lang::t("A picture from your PC. PNG with a see-through background looks best.").into(),
            };
            let mut top = card(
                "\u{E737}",
                crate::lang::t("Top bar"),
                None,
                vec![
                    Section {
                        header: None,
                        rows: vec![
                            row("bar_style", "\u{E771}", crate::lang::t("Style"), crate::lang::t("Clear shows your wallpaper as it is. Progressive blur fades out towards the lower edge."), Choice(vec![("clear".into(), crate::lang::t("Clear").into()), ("blur".into(), crate::lang::t("Blur").into()), ("progressive".into(), crate::lang::t("Progressive blur").into()), ("solid".into(), crate::lang::t("Solid").into())])),
                            row("bar_size", "\u{E740}", crate::lang::t("Size"), crate::lang::t("Its height, and how big the words and pictures in it are"), Choice(vec![("small".into(), crate::lang::t("Small").into()), ("medium".into(), crate::lang::t("Medium").into()), ("large".into(), crate::lang::t("Large").into())])),
                            row("bar_match", "\u{E790}", crate::lang::t("Match the maximized window"), crate::lang::t("The bar takes on its colour or blur, so the two look like one"), Toggle),
                        ],
                    },
                    Section {
                        header: Some(crate::lang::t("What it shows")),
                        rows: vec![
                            row("bar_icon", "\u{E8B9}", crate::lang::t("Icon"), crate::lang::t("At the start of the bar. It opens the dock's menu."), Choice(vec![("dock".into(), crate::lang::t("Not Another Dock").into()), ("windows".into(), crate::lang::t("Windows").into()), ("picture".into(), crate::lang::t("Your own").into())])),
                            Row {
                                enabled: bar.icon == "picture",
                                ..row("bar_picture", "\u{E8E5}", crate::lang::t("Your own icon"), &own, Button(crate::lang::t("Choose")))
                            },
                            row("bar_window_menu", "\u{E737}", crate::lang::t("Window menu"), crate::lang::t("Your open windows, beside the app's name"), Toggle),
                            row("bar_search", "\u{E721}", crate::lang::t("Search button"), crate::lang::t("The magnifying glass. Your search shortcut works without it."), Toggle),
                            row("bar_date", "\u{E787}", crate::lang::t("Date"), crate::lang::t("Beside the time"), Toggle),
                            row("bar_language", "\u{F2B7}", crate::lang::t("Keyboard language"), crate::lang::t("When Windows has two or more. Click it to switch."), Toggle),
                        ],
                    },
                    Section {
                        header: Some(crate::lang::t("Tips")),
                        rows: vec![row("bar_tips", "\u{E946}", crate::lang::t("Arranging the bar"), crate::lang::t("Drag widgets and app icons in the bar to change their order. Drag an app icon down out of the bar to tuck it away behind the arrow. Right-click a widget for its size."), Note)],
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
            crate::lang::t("Hiding"),
            Some("auto_hide"),
            one(vec![
                row("auto_hide", "\u{E7C4}", crate::lang::t("Automatically hide the dock"), crate::lang::t("Push the mouse to the bottom edge of the screen to bring it back"), Toggle),
                Row { enabled: auto, ..row("smart_hide", "\u{E7C4}", crate::lang::t("Only hide when a window is in the way"), crate::lang::t("When nothing covers the dock, it stays visible"), Toggle) },
                Row {
                    enabled: auto,
                    ..row("auto_hide_delay_ms", "\u{E916}", crate::lang::t("Hide delay"), crate::lang::t("How long to wait after the mouse leaves"), Slider { min: 0.0, max: 2000.0, step: 50.0, unit: " ms", decimals: 0 })
                },
                row("reserve_space", "\u{E740}", crate::lang::t("Keep maximized windows above the dock"), crate::lang::t("Reserve this edge and turn off automatic hiding"), Toggle),
                row("hide_in_fullscreen", "\u{E740}", crate::lang::t("Hide during full-screen apps"), crate::lang::t("Games and videos get the whole screen"), Toggle),
            ]),
        );
        hiding.summary = match (auto, c.behavior.smart_hide) {
            (false, _) => crate::lang::t("Always shown").into(),
            (true, true) => crate::lang::t("Hides when a window is in the way").into(),
            (true, false) => crate::lang::t("Hides when the mouse leaves").into(),
        };
        let mut apps = card(
            "\u{E890}",
            crate::lang::t("Apps & previews"),
            None,
            one(vec![
                row("show_running_apps", "\u{E71D}", crate::lang::t("Show open apps that aren't pinned"), crate::lang::t("They appear after a divider"), Toggle),
                row("drag_to_pin", "\u{E718}", crate::lang::t("Drag to pin"), crate::lang::t("Drop a file, shortcut or app from Explorer, the desktop or Start onto the dock to keep it there"), Toggle),
                row("recycle_bin", "\u{E74D}", crate::lang::t("Recycle Bin"), crate::lang::t("At the end of the dock. Drop files on it to recycle them; right-click to empty it"), Toggle),
                row("window_previews", "\u{E890}", crate::lang::t("Window previews"), crate::lang::t("Rest the mouse on an open app to see each of its windows"), Toggle),
                row("memory_only_previews", "\u{E72E}", crate::lang::t("Keep previews in memory only"), crate::lang::t("Clear saved window images. Minimized previews may be missing after a restart."), Toggle),
                row("preview_title_size", "\u{E8D2}", crate::lang::t("Preview title size"), crate::lang::t("How big window names are over the previews"), Slider { min: 9.0, max: 20.0, step: 1.0, unit: " pt", decimals: 0 }),
                row("preview_title_bold", "\u{E8DD}", crate::lang::t("Bold preview titles"), crate::lang::t("Window names over the previews in bold"), Toggle),
                row("end_task", "\u{E733}", crate::lang::t("End task"), crate::lang::t("In an open app's right-click menu: ends the app straight away, like the taskbar's"), Toggle),
            ]),
        );
        apps.summary = Self::list(&[(c.behavior.show_running_apps, crate::lang::t("Open apps shown")), (c.previews.window_previews, crate::lang::t("Window previews"))], crate::lang::t("Pinned apps only"));
        let mut starting = card(
            "\u{E7E8}",
            crate::lang::t("Starting"),
            if cfg!(feature = "store") { None } else { Some("startup") },
            one(if cfg!(feature = "store") {
                vec![row("store_startup", "\u{E7E8}", crate::lang::t("Start with Windows"), crate::lang::t("Manage Not Another Dock in Windows Startup apps"), Button(crate::lang::t("Open")))]
            } else { vec![
                row("startup", "\u{E7E8}", crate::lang::t("Start with Windows"), crate::lang::t("Open Not Another Dock when you sign in"), Toggle),
                Row {
                    enabled: self.startup,
                    ..row(
                        "startup_mode",
                        "\u{E945}",
                        crate::lang::t("How it starts"),
                        crate::startup::MODES.iter().find(|m| m.0 == crate::startup::mode()).map_or("", |m| crate::lang::t(m.3)),
                        Choice(crate::startup::MODES.iter().map(|m| (m.0.to_string(), crate::lang::t(m.1).to_string())).collect()),
                    )
                },
                row(
                    "startup_tips",
                    "\u{E946}",
                    crate::lang::t("About the ways to start"),
                    crate::lang::t("Normal starts with your other startup apps. Early starts first, without their wait. Service starts the dock the moment you sign in, before anything else. Early and Service may show a Windows prompt asking for your OK."),
                    Note,
                ),
            ] }),
        );
        starting.summary = if cfg!(feature = "store") {
            crate::lang::t("Managed by Windows").into()
        } else if self.startup {
            crate::lang::tf("Starts with Windows · {}", &[&(self.shown(&starting.sections, "startup_mode"))])
        } else {
            crate::lang::t("Doesn't start with Windows").into()
        };
        // Each language under its own name, so it can be found whatever is shown now.
        let mut languages = vec![("system".to_string(), crate::lang::t("Follow Windows").to_string())];
        languages.extend(crate::lang::LANGUAGES.iter().map(|l| (l.code.to_string(), l.name.to_string())));
        let mut language = card(
            "\u{E774}",
            crate::lang::t("Language"),
            None,
            one(vec![row("language", "\u{E774}", crate::lang::t("Language"), crate::lang::t("The language the dock speaks"), Choice(languages))]),
        );
        language.summary = self.shown(&language.sections, "language");
        let mut options = vec![("main".to_string(), crate::lang::t("Main display").to_string()), ("all".to_string(), crate::lang::t("All displays").to_string())];
        for (i, name) in self.displays.iter().enumerate() {
            options.push(((i + 1).to_string(), name.clone()));
        }
        let all = self.get_choice("display") == "all" && self.displays.len() > 1;
        let mut displays = card(
            "\u{E7F4}",
            crate::lang::t("Displays"),
            None,
            one(vec![
                row("display", "\u{E7F4}", crate::lang::t("Show the dock on"), "", Choice(options)),
                Row { enabled: all, ..row("only_this_display_apps", "\u{E7F4}", crate::lang::t("Each dock shows only apps on its display"), crate::lang::t("With the dock on all displays"), Toggle) },
            ]),
        );
        displays.summary = self.shown(&displays.sections, "display");
        let oled = Card {
            summary: crate::lang::t("Drifts and dims so the dock can't burn into an OLED screen").into(),
            ..card(
                "\u{E706}",
                crate::lang::t("OLED care"),
                Some("oled_care"),
                one(vec![row(
                    "oled_care",
                    "\u{E706}",
                    crate::lang::t("OLED care"),
                    if self.cfg.glass().liquid && self.cfg.appearance.top_bar {
                        crate::lang::t("The dock and the top bar drift a few pixels every couple of minutes and dim when you're away, so they can't burn into an OLED screen")
                    } else {
                        crate::lang::t("The dock drifts a few pixels every couple of minutes and dims when you're away, so it can't burn into an OLED screen")
                    },
                    Toggle,
                )]),
            )
        };
        Page { cards: vec![language, hiding, apps, starting, displays, oled], sections: Vec::new() }
    }

    fn animations_page(&self) -> Page {
        let c = self.cfg;
        let reduce = c.animation.reduce_motion;
        let speed = Slider { min: 50.0, max: 200.0, step: 5.0, unit: " %", decimals: 0 };
        let effects = Card {
            summary: if reduce { crate::lang::t("Reduced motion").into() } else { Self::list(&[(c.animation.magic_lamp, crate::lang::t("Magic lamp")), (c.animation.bounce_on_launch, crate::lang::t("Bounce"))], crate::lang::t("No effects")) },
            ..card(
                "\u{E945}",
                crate::lang::t("Effects"),
                None,
                one(vec![
                    Row {
                        enabled: !reduce,
                        ..row("magic_lamp", "\u{E945}", crate::lang::t("Magic-lamp minimize"), crate::lang::t("Windows pour into their dock icon when minimized, and back out when restored"), Toggle)
                    },
                    Row {
                        enabled: !reduce && c.animation.magic_lamp,
                        ..row(
                            "lamp_style",
                            "\u{E945}",
                            crate::lang::t("Minimize style"),
                            crate::lang::t("Scale: the window shrinks straight into its icon. Genie: it bends into a funnel and pours in"),
                            Choice(vec![("scale".into(), crate::lang::t("Scale").into()), ("genie".into(), crate::lang::t("Genie").into())]),
                        )
                    },
                    Row { enabled: !reduce, ..row("bounce_on_launch", "\u{E768}", crate::lang::t("Bounce when launching an app"), "", Toggle) },
                    row("hover_glide", "\u{E7C2}", crate::lang::t("Slide hover highlights"), crate::lang::t("Move the highlight between window previews, playback and tray controls"), Toggle),
                    row("reduce_motion", "\u{E7B3}", crate::lang::t("Reduce motion"), crate::lang::t("Short fades instead of big moves: pop-ups fade in place, no magic lamp, no bouncing"), Toggle),
                ]),
            )
        };
        let mut speeds = card(
            "\u{EC4A}",
            crate::lang::t("Speed"),
            None,
            one(vec![
                row("anim_speed", "\u{EC4A}", crate::lang::t("Overall speed"), crate::lang::t("Every animation at once. Higher is faster: 200 % takes half the time"), speed.clone()),
                row("animation_ms", "\u{E916}", crate::lang::t("Dock icons"), crate::lang::t("How long icons take to grow, slide and settle. Lower is snappier, 0 turns it off"), Slider { min: 0.0, max: 400.0, step: 10.0, unit: " ms", decimals: 0 }),
                row("popup_speed", "\u{E8A7}", crate::lang::t("Pop-ups"), crate::lang::t("Quick Settings, the calendar and menus opening and closing"), speed.clone()),
                Row { enabled: !reduce && c.animation.magic_lamp, ..row("lamp_speed", "\u{E945}", crate::lang::t("Magic lamp"), crate::lang::t("Windows minimizing into the dock and coming back"), speed.clone()) },
                row("preview_speed", "\u{E890}", crate::lang::t("Window previews"), crate::lang::t("Previews opening, closing and gliding between apps"), speed),
            ]),
        );
        speeds.summary = crate::lang::tf("Overall {}", &[&(self.shown(&speeds.sections, "anim_speed"))]);
        Page { cards: vec![effects, speeds], sections: Vec::new() }
    }

    fn clock_and_tray_page(&self) -> Page {
        Page {
            cards: Vec::new(),
            sections: vec![
                Section {
                    header: None,
                    rows: vec![
                        row("status_area", "\u{E823}", crate::lang::t("Show clock and tray icons"), crate::lang::t("Time, date, tray icons, network, sound and battery at the right end of the dock"), Toggle),
                        row("native_tray_menus", "\u{E8FD}", crate::lang::t("Use original tray menus"), crate::lang::t("Show all commands and submenus provided by each app. Turn off for glass menus."), Toggle),
                        row("own_popups", "\u{EA8F}", crate::lang::t("Notification pop-ups from the dock"), crate::lang::t("New notifications pop up in the dock's own look. Turn on Do not disturb in Windows so each one shows only once."), Toggle),
                        row("clock_seconds", "\u{E916}", crate::lang::t("Show seconds"), crate::lang::t("The clock shows seconds too"), Toggle),
                        row("keyboard_language", "\u{F2B7}", crate::lang::t("Show keyboard language"), crate::lang::t("Next to the clock, when Windows has two or more. Click it to switch."), Toggle),
                        row("stack_status_icons", "\u{E8A9}", crate::lang::t("Stack network, sound and battery"), crate::lang::t("On a side dock, one above the other and bigger, instead of side by side"), Toggle),
                        row("show_status_labels", "\u{E823}", crate::lang::t("Show clock and tray labels"), crate::lang::t("Include Quick Settings and hidden icons"), Toggle),
                        row("tip_delay_ms", "\u{E823}", crate::lang::t("Label delay"), crate::lang::t("How long to rest the mouse on the clock or a tray icon before its label shows"), Slider { min: 0.0, max: 2000.0, step: 50.0, unit: " ms", decimals: 0 }),
                        row("hide_taskbar", "\u{E7C4}", crate::lang::t("Hide the Windows taskbar"), crate::lang::t("It comes back when you quit Not Another Dock"), Toggle),
                    ],
                },
                Section {
                    header: Some(crate::lang::t("Tips")),
                    rows: vec![row(
                        "tips",
                        "\u{E946}",
                        crate::lang::t("Using the clock and tray"),
                        crate::lang::t("Click the clock for notifications and the calendar. Click the network or volume icons for Quick Settings, or scroll over them to change the volume. Right-click either one for more."),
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
                    header: Some(crate::lang::t("Sliders")),
                    rows: vec![
                        row("qs_brightness", "\u{E706}", crate::lang::t("Brightness"), crate::lang::t("For screens whose brightness can be set from Windows"), Toggle),
                        Row { enabled: bright, ..row("qs_brightness_all", "\u{E7F4}", crate::lang::t("A slider for every display"), crate::lang::t("Off: only the display Quick Settings opens on"), Toggle) },
                        row("qs_volume", "\u{E995}", crate::lang::t("Volume"), "", Toggle),
                        row("qs_mic", "\u{E720}", crate::lang::t("Microphone"), crate::lang::t("Its level; click its icon to mute it"), Toggle),
                        Row { enabled: sound, ..row("qs_devices", crate::lang::more(), crate::lang::t("Choose the sound device"), crate::lang::t("An arrow by the volume and microphone sliders to pick the speakers or microphone"), Toggle) },
                    ],
                },
                Section {
                    header: Some(crate::lang::t("Bottom bar")),
                    rows: vec![row("qs_battery", "\u{EBA7}", crate::lang::t("Battery"), crate::lang::t("On PCs with a battery"), Toggle)],
                },
                Section {
                    header: Some(crate::lang::t("Tips")),
                    rows: vec![row(
                        "qs_tips",
                        "\u{E946}",
                        crate::lang::t("Choosing the tiles"),
                        if self.cfg.glass().liquid {
                            crate::lang::t("Click Edit Controls at the bottom of Quick Settings to add or take away tiles. Drag a tile to move it.")
                        } else {
                            crate::lang::t("Click the pencil at the bottom of Quick Settings to add or take away tiles. Drag a tile to move it.")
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
            let mut options = vec![("keep".to_string(), crate::lang::t("Edit").to_string())];
            let mut offer = |on: bool, id: &str, words: &str| if on {
                options.push((id.into(), words.into()));
            };
            offer(i > 0, "up", crate::lang::t("Move Left"));
            offer(i + 1 < list.len(), "down", crate::lang::t("Move Right"));
            offer(true, "change", crate::lang::t("Change City"));
            offer(list.len() > 1, "remove", crate::lang::t("Remove"));
            row(key, "\u{E917}", name, crate::lang::t("On the wide clock"), Choice(options))
        }).collect();
        let search = cities::search_now();
        let room = changing.is_some() || list.len() < cities::MOST;
        let title = changing.map_or_else(|| crate::lang::t("Add a city").to_string(), |i| crate::lang::tf("Change {}", &[&(list[i].0)]));
        let said = if !room {
            crate::lang::t("Four is the most. Change or remove one first")
        } else if search.words.is_empty() {
            crate::lang::t("Type its name and press Enter")
        } else if search.failed {
            crate::lang::t("Couldn't look it up. Check the connection and try again")
        } else {
            match &search.found {
                None => crate::lang::t("Looking\u{2026}"),
                Some(f) if f.is_empty() => crate::lang::t("No city by that name"),
                Some(_) => crate::lang::t("Pick the one you mean"),
            }
        };
        rows.push(Row { enabled: room, ..row("clock_search", "\u{E721}", &title, said, Text(crate::lang::t("Type a city, like Amman"))) });
        if room {
            let button = if changing.is_some() { crate::lang::t("Use") } else { crate::lang::t("Add") };
            rows.extend(search.found.iter().flatten().zip(super::CITY_HITS).map(|(f, key)| row(key, "\u{E707}", &f.city.0, &f.place, Button(button))));
        }
        let mut small = vec![(String::new(), crate::lang::t("This PC").to_string())];
        small.extend(list.iter().map(|c| (cities::write(c), c.0.clone())));
        if let Some(c) = cities::small(w).filter(|c| !list.contains(c)) {
            small.push((w.clock_small_city.clone(), c.0));
        }
        rows.push(row("clock_small", "\u{E917}", crate::lang::t("Small clock"), crate::lang::t("Which city's time the small clock shows"), Choice(small)));
        Card {
            summary: list.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" \u{B7} "),
            ..card("\u{E917}", crate::lang::t("Clock"), None, one(rows))
        }
    }

    /// Where BatteryHub is, and the button to open or get it.
    fn hub_row(&self) -> Row {
        use crate::widgets::battery::{HUB_NOTE, Hub, hub};
        let (title, said, button) = match hub() {
            Hub::Running => (crate::lang::t("BatteryHub"), crate::lang::t("Its alerts, icons and taskbar are set in its own menu"), crate::lang::t("Open")),
            Hub::Installed => (crate::lang::t("BatteryHub is closed"), crate::lang::t(HUB_NOTE), crate::lang::t("Open")),
            Hub::Missing => (crate::lang::t("Get BatteryHub"), crate::lang::t(HUB_NOTE), crate::lang::t("Get it")),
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
            let how = if shown(d, w) { crate::lang::t("Shown") } else { crate::lang::t("Left out") };
            [
                row(super::device_key("battery_show", &d.id), "\u{E83F}", name, &format!("{how} \u{B7} {}%", d.percent), Toggle),
                row(super::device_key("battery_name", &d.id), "\u{E8AC}", &crate::lang::tf("Name for {}", &[&(d.name)]), crate::lang::t("Only in the dock. Empty keeps its own"), Text(crate::lang::t("Type a name"))),
            ]
        }).collect()
    }

    fn widgets_page(&self) -> Page {
        let c = self.cfg;
        let width = |key: &'static str| if c.bar() {
            // In the bar along the top a widget has three sizes instead.
            row(BAR_SIZES.iter().find(|k| k.0 == key).map_or(key, |k| k.1), "\u{E9A6}", crate::lang::t("Size in the top bar"), crate::lang::t("Small is just its picture, large shows all it has. Or right-click it in the bar."),
                Choice(vec![("small".into(), crate::lang::t("Small").into()), ("medium".into(), crate::lang::t("Medium").into()), ("large".into(), crate::lang::t("Large").into())]))
        } else if c.layout.dock_edge.side() {
            row(key, "\u{E9A6}", crate::lang::t("Detail"), crate::lang::t("Drag the top or bottom edge to change how much is shown."),
                Slider { min: 1., max: 3., step: 1., unit: "", decimals: 0 })
        } else {
            let (min, max) = super::width_ends(&key[6..]);
            row(key, "\u{E9A6}", crate::lang::t("Width"), crate::lang::t("Or drag its outer edge on the dock. All the way left: Auto (fits what it shows)"), Slider { min, max, step: 2.0, unit: " px", decimals: 0 })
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
            rows[0].desc = if crate::widgets::in_center(c, id) { crate::lang::t("It's in the notification center. Remove it there to show it here") } else { crate::lang::t("It's on the desktop. Right-click it there to move it back") }.into();
            Card { summary: crate::lang::t("In the notification center").into(), ..card(icon, id.title(), None, one(rows)) }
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
                    crate::lang::t("The song from any music app").into(),
                    vec![
                        row("now_playing", "\u{E8D6}", crate::lang::t("Show what's playing"), crate::lang::t("The song from any music app (Spotify, a browser, Apple Music…) on the dock"), Toggle),
                        sub(c.widgets.now_playing, row("now_playing_art", "\u{EB9F}", crate::lang::t("Album art"), crate::lang::t("The cover next to the song"), Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_app_icon", "\u{ECAA}", crate::lang::t("App logo"), crate::lang::t("A small logo of the app that's playing, on the cover"), Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_controls", "\u{E768}", crate::lang::t("Play buttons"), crate::lang::t("Previous, play/pause and next"), Toggle)),
                        sub(c.widgets.now_playing && c.widgets.now_playing_controls, row("now_playing_volume", "\u{E767}", crate::lang::t("Volume bar"), crate::lang::t("Adjust only the playing app when Windows exposes its audio session"), Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_bar", "\u{E9D2}", crate::lang::t("Progress bar"), crate::lang::t("A thin bar showing how far through the song it is"), Toggle)),
                        sub(c.widgets.now_playing, row("now_playing_paused", "\u{E769}", crate::lang::t("Keep it when paused"), crate::lang::t("Off: it goes away when the music stops"), Toggle)),
                        sub(c.widgets.now_playing, width("width:music")),
                    ],
                ),
                widget(
                    "\u{E9CA}",
                    W::Weather,
                    "weather",
                    format!("{} · {unit}", if city.is_empty() { crate::lang::t("Where you are") } else { city }),
                    vec![
                        row("weather", "\u{E9CA}", crate::lang::t("Show the weather"), crate::lang::t("The temperature and sky where you are"), Toggle),
                        sub(c.widgets.weather, row("weather_city", "\u{E707}", crate::lang::t("City"), crate::lang::t("Where to show the weather for"), Text(crate::lang::t("Type a city, like London")))),
                        sub(c.widgets.weather, row("weather_fahrenheit", "\u{E9CA}", crate::lang::t("Fahrenheit"), crate::lang::t("Off: Celsius"), Toggle)),
                        sub(c.widgets.weather, width("width:weather")),
                    ],
                ),
                widget(
                    "\u{E9D9}",
                    W::Resources,
                    "resources",
                    Self::list(&[(c.widgets.resources_cpu, crate::lang::t("Processor")), (c.widgets.resources_memory, crate::lang::t("Memory")), (c.widgets.resources_gpu, crate::lang::t("Graphics")), (c.widgets.resources_network, crate::lang::t("Network"))], crate::lang::t("Nothing chosen")),
                    vec![
                        row("resources", "\u{E9D9}", crate::lang::t("Show resources"), crate::lang::t("How busy your PC is"), Toggle),
                        sub(c.widgets.resources, row("resources_cpu", "\u{E950}", crate::lang::t("Processor"), crate::lang::t("CPU use"), Toggle)),
                        sub(c.widgets.resources, row("resources_memory", "\u{E964}", crate::lang::t("Memory"), crate::lang::t("How much memory is in use"), Toggle)),
                        sub(c.widgets.resources, row("resources_gpu", "\u{E7F4}", crate::lang::t("Graphics"), crate::lang::t("GPU use"), Toggle)),
                        sub(c.widgets.resources, row("resources_network", "\u{E839}", crate::lang::t("Network"), crate::lang::t("Download and upload speed"), Toggle)),
                        sub(c.widgets.resources, width("width:resources")),
                    ],
                ),
                widget(
                    "\u{E9D2}",
                    W::Stocks,
                    "stocks",
                    if symbols.is_empty() { crate::lang::t("No symbols yet").into() } else { symbols.to_string() },
                    vec![
                        row("stocks", "\u{E9D2}", crate::lang::t("Show stocks"), crate::lang::t("Prices and how much they moved today"), Toggle),
                        sub(c.widgets.stocks, row("stocks_symbols", "\u{E8EC}", crate::lang::t("Symbols"), crate::lang::t("Separated by commas"), Text("AAPL, MSFT"))),
                        sub(c.widgets.stocks, row("stocks_scroll", "\u{E895}", crate::lang::t("Scroll by itself"), crate::lang::t("When they don't all fit, move on to the next every few seconds. Waits while the mouse is on it"), Toggle)),
                        sub(c.widgets.stocks, width("width:stocks")),
                    ],
                ),
                widget(
                    "\u{E83F}",
                    W::Battery,
                    "battery_hub",
                    crate::lang::t("Your wireless keyboard, mouse, headset and controller").into(),
                    vec![
                        row("battery_hub", "\u{E83F}", crate::lang::t("Show device batteries"), crate::lang::t("Bluetooth devices, and others through the BatteryHub app"), Toggle),
                        self.hub_row(),
                        sub(c.widgets.battery_hub, row("battery_hub_hidden", "\u{E7B3}", crate::lang::t("Include devices hidden in BatteryHub"), crate::lang::t("Show them here even if BatteryHub keeps them out of the taskbar"), Toggle)),
                        sub(c.widgets.battery_hub, row("battery_motion", "\u{E7B3}", crate::lang::t("Battery animations"), crate::lang::t("Bubbles while charging and moving levels. Off, batteries stay still"), Toggle)),
                        sub(c.widgets.battery_hub, width("width:battery")),
                    ].into_iter().chain(self.device_rows()).collect(),
                ),
                widget(
                    "\u{E896}",
                    W::Steam,
                    "steam_downloads",
                    crate::lang::t("Only while something downloads").into(),
                    vec![
                        row("steam_downloads", "\u{E896}", crate::lang::t("Show downloads"), crate::lang::t("Only while Steam or a browser downloads something"), Toggle),
                        sub(c.widgets.steam_downloads, row("downloads_browsers", "\u{E774}", crate::lang::t("Browser downloads"), crate::lang::t("Files coming into your Downloads folder. Off: Steam only"), Toggle)),
                        sub(c.widgets.steam_downloads, width("width:steam")),
                    ],
                ),
                widget(
                    "\u{E943}",
                    W::CodexUsage,
                    "codex_usage",
                    crate::lang::t("Rate limits for the ChatGPT account used by Codex CLI").into(),
                    vec![
                        row("codex_usage", "\u{E943}", crate::lang::t("Show Codex usage"), crate::lang::t("Reads usage windows from your signed-in Codex CLI"), Toggle),
                        row("codex_usage_setup", "\u{E897}", crate::lang::t("Codex CLI setup"), crate::lang::t("Install Codex CLI and sign in with ChatGPT"), Button(crate::lang::t("Open guide"))),
                        sub(c.widgets.codex_usage, width("width:codex_usage")),
                    ],
                ),
                widget(
                    "\u{E9D9}",
                    W::ClaudeUsage,
                    "claude_usage",
                    crate::lang::t("Rate limits for the Claude plan signed in on this PC").into(),
                    vec![
                        row("claude_usage", "\u{E9D9}", crate::lang::t("Show Claude usage"), crate::lang::t("Reads your plan's usage from Claude, the Claude app or your Claude Code status line"), Toggle),
                        sub(c.widgets.claude_usage, row("claude_usage_signin", "\u{E72E}", crate::lang::t("Ask Claude with your sign-in"), crate::lang::t("Uses the Claude Code sign-in on this PC to ask Anthropic every 5 minutes. Off: local readings only"), Toggle)),
                        row("claude_usage_setup", "\u{E897}", crate::lang::t("Claude Code setup"), crate::lang::t("Configure the optional local status line helper"), Button(crate::lang::t("Open guide"))),
                        sub(c.widgets.claude_usage, width("width:claude_usage")),
                    ],
                ),
            ].into_iter().chain(calendar_card(c).then(|| {
                // (The notification center only has widgets with liquid glass; a calendar on the
                // desktop is in every look.)
                let links = c.widgets.calendar_links.trim();
                let failed = crate::calendar::links::failed();
                Card {
                    summary: if links.is_empty() { crate::lang::t("Show your events in the notification center").into() } else if let [(i, why), ..] = failed[..] {
                        // (Which one, when there are more.)
                        if crate::calendar::links::split(links).len() > 1 { crate::lang::tf("Link {}: {why}", &[&(i + 1), &(why)]) } else { why.into() }
                    } else { crate::lang::t("Your events, from your calendar link").into() },
                    ..card("\u{E787}", crate::lang::t("Calendar"), None, one(vec![
                        row("calendar_links", "\u{E71B}", crate::lang::t("Private calendar link"), crate::lang::t("From Google Calendar or Outlook. It stays on this PC"), Text(crate::lang::t("Paste the link (iCal)"))),
                    ]))
                }
            })).chain((c.glass().liquid || crate::widgets::on_desktop(c, crate::cards::tile::Kind::Clock)).then(|| self.clock_card())).collect(),
            // (Liquid glass draws them its own way.)
            sections: (!c.glass().liquid).then(|| Section {
                header: Some(crate::lang::t("Widget style")),
                rows: vec![row("widget_style", "\u{E790}", crate::lang::t("Widget style"), crate::lang::t("How the widgets look in the dock, and what opens when you click one"), Choice(crate::config::WidgetStyle::ALL.iter().map(|s| (s.1.to_string(), crate::lang::t(s.2).to_string())).collect()))],
            }).or_else(|| (c.bar() || !c.layout.dock_edge.side()).then(|| Section {
                header: Some(crate::lang::t("Widget style")),
                rows: vec![row("liquid_widgets", "\u{E790}", crate::lang::t("Widget style"), if c.bar() { crate::lang::t("In colour, or see-through like the top bar") } else { crate::lang::t("In colour, or see-through like the rest of the dock") }, Choice(vec![("color".into(), crate::lang::t("Colour").into()), ("glass".into(), crate::lang::t("Glass").into())]))],
            })).into_iter().chain([Section {
                header: Some(crate::lang::t("Tips")),
                rows: vec![
                    row(
                        "widgets_tips",
                        "\u{E946}",
                        crate::lang::t("Moving and sizing widgets"),
                        if c.bar() {
                            crate::lang::t("Drag a widget along the top bar to move it. Click it for its details, right-click it for its size and options.")
                        } else {
                            crate::lang::t("Click a widget for its details. Drag it on the dock to move it to either side of the apps. Drag the outer edge on a bottom dock, or either end on a side dock to change detail. Right-click it for its options.")
                        },
                        Note,
                    ),
                    row(
                        "widgets_tips2",
                        "\u{E946}",
                        crate::lang::t("Using Now playing"),
                        if c.widget_look().is_some() {
                            crate::lang::t("Click the song for its cover and play buttons, then the cover to go to the app that's playing it. It works with any app that shows in Windows' own media controls.")
                        } else {
                            crate::lang::t("Click the song to go to the app that's playing it. It works with any app that shows in Windows' own media controls.")
                        },
                        Note,
                    ),
                ],
            }]).collect(),
        }
    }

    fn search_page(&self) -> Page {
        let mut exclusions = vec![row("search_excluded_folders", "\u{E8B7}", crate::lang::t("Exclude a folder"),
            crate::lang::t("Hide the folder and its contents from search and frequent items."), Button(crate::lang::t("Add folder")))];
        for path in &self.cfg.search.excluded_folders {
            let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
            exclusions.push(row("remove_exclusion", "\u{E8B7}", name, path, Button(crate::lang::t("Remove"))));
        }
        Page { sections: Vec::new(), cards: vec![
            card("\u{E721}", crate::lang::t("General"), None, one(vec![
                row("search_shortcut", "\u{E765}", crate::lang::t("Open dock search"), crate::lang::t("Win replaces Start when pressed alone"), Choice(crate::search::SHORTCUTS.iter().map(|(k,v)| (k.to_string(),crate::lang::t(v).to_string())).collect())),
                row("search_limit", "\u{E8FD}", crate::lang::t("Visible results"), crate::lang::t("Scroll for more. Best match appears closest to the dock"), Slider { min: 1.0, max: 15.0, step: 1.0, unit: "", decimals: 0 }),
                row("search_mode", "\u{E7F4}", crate::lang::t("Search placement"), crate::lang::t("Keep side pills, hide them, or float above the desktop"), Choice(vec![("dock".into(),crate::lang::t("Replace app strip").into()),("whole".into(),crate::lang::t("Hide side pills").into()),("floating".into(),crate::lang::t("Floating").into())])),
                row("search_app_icons", "\u{E71D}", crate::lang::t("Show result icons"), crate::lang::t("Show app, tool and file icons and cached photo previews"), Toggle),
                row("search_learning", "\u{E9D9}", crate::lang::t("Learn from app launches"), crate::lang::t("Prioritize apps opened from Search. Scores stay on this PC."), Toggle),
                row("search_file_learning", "\u{E8B7}", crate::lang::t("Learn from files and folders"), crate::lang::t("Remember local paths opened from Search, encrypted for your Windows account"), Toggle),
                row("search_frequent", "\u{E823}", crate::lang::t("Show frequent items"), crate::lang::t("Show up to five items from enabled learning sources before you type"), Toggle),
                row("search_reset_learning", "\u{E74D}", crate::lang::t("Clear app history"), crate::lang::t("Reset app rankings"), Button(crate::lang::t("Clear##history"))),
                row("search_reset_files", "\u{E74D}", crate::lang::t("Clear file and folder history"), crate::lang::t("Forget saved paths and rankings without deleting your files"), Button(crate::lang::t("Clear##history"))),
            ])),
            card("\u{E8B7}", crate::lang::t("Sources"), None, one(vec![
                row("search_apps", "\u{E71D}", crate::lang::t("Apps"), crate::lang::t("Installed desktop and Store apps"), Toggle),
                row("search_settings", "\u{E713}", crate::lang::t("Windows Settings"), crate::lang::t("Find settings and power commands such as restart or shutdown"), Toggle),
                row("search_index", "\u{E8B7}", crate::lang::t("Indexing options"), crate::lang::t("Choose indexed folders and file types or rebuild the Windows index"), Button(crate::lang::t("Manage"))),
                row("search_catalog", "\u{E72C}", crate::lang::t("App index"), crate::lang::t("Refresh installed apps for dock search"), Button(crate::lang::t("Refresh"))),
                row("search_work", "\u{E753}", crate::lang::t("OneDrive and SharePoint"), crate::lang::t("Search synced names, or type work budget for synced results and Microsoft 365 online."), Toggle),
                row("search_sync_folder", "\u{E8B7}", crate::lang::t("Extra sync folder"), crate::lang::t("Optional. Paste a local folder path from Explorer if a library is missing."), Text(crate::lang::t("Automatic detection"))),
                row("search_files", "\u{E8B7}", crate::lang::t("Files and folders"), crate::lang::t("Search names in the Windows index"), Toggle),
                row("search_contents", "\u{E8A5}", crate::lang::t("File contents"), crate::lang::t("Include text from indexed documents"), Toggle),
            ])),
            card("\u{E8B7}", crate::lang::t("Excluded folders"), None, one(exclusions)),
            card("\u{E710}", crate::lang::t("Add-ons"), None, one(vec![
                row("search_calculator", "\u{E8EF}", crate::lang::t("Calculator"), crate::lang::t("Try 12 * (5 + 2). Press Enter to copy the answer."), Toggle),
                row("search_units", "\u{E8CB}", crate::lang::t("Unit converter"), crate::lang::t("Try 10 km to mi, 72 f to c or 5 kg to lb."), Toggle),
                row("search_custom", "\u{E943}", crate::lang::t("Custom shortcuts"), crate::lang::t("Open a web search only when you choose its result."), Toggle),
                row("addon_folder", "\u{E8B7}", crate::lang::t("Manage add-ons"), crate::lang::t("Add or remove shortcut JSON files here. Changes apply the next time search opens."), Button(crate::lang::t("Open folder"))),
            ])),
            card("\u{E774}", crate::lang::t("Shortcuts"), None, one(vec![
                row("addon_name", "\u{E8D2}", crate::lang::t("Name"), crate::lang::t("Shown in results"), Text(crate::lang::t("Example: Wikipedia"))),
                row("addon_keyword", "\u{E765}", crate::lang::t("Keyword"), crate::lang::t("Type the keyword and a space before your search."), Text("wiki")),
                row("addon_url", "\u{E774}", crate::lang::t("HTTPS address"), crate::lang::t("Use {query} where the search text belongs."), Text("https://example.org/?q={query}")),
                row("addon_create", "\u{E710}", crate::lang::t("Create add-on"), crate::lang::t("Save a shareable JSON file in your add-ons folder."), Button(crate::lang::t("Create"))),
            ])),
        ]}
    }

    fn profiles_page(&self) -> Page {
        Page { cards: Vec::new(), sections: vec![
            Section { header: Some(crate::lang::t("Desktop profiles")), rows: vec![
                row("save_profile", "\u{E74E}", crate::lang::t("Save a profile"), crate::lang::t("Name this layout, appearance, widget setup and set of pins"), Button(crate::lang::t("Save as"))),
                row("load_profile", "\u{E8E5}", crate::lang::t("Switch profile"), crate::lang::t("Keep your current search, privacy and Windows taskbar settings"), Button(crate::lang::t("Choose"))),
            ]},
            Section { header: Some(crate::lang::t("Layout presets")), rows: vec![
                row("preset_compact", "\u{E8A0}", crate::lang::t("Compact"), crate::lang::t("Bottom edge, small icons and close spacing"), Button(crate::lang::t("Apply"))),
                row("preset_focus", "\u{E7B3}", crate::lang::t("Focus"), crate::lang::t("Hide the bottom dock until you reach the edge"), Button(crate::lang::t("Apply"))),
                row("preset_side", "\u{E700}", crate::lang::t("Left rail"), crate::lang::t("Keep the dock visible along the left edge"), Button(crate::lang::t("Apply"))),
            ]},
            Section { header: Some(crate::lang::t("Settings and pins")), rows: vec![
                row("back_up", "\u{E74E}", crate::lang::t("Back up now"), crate::lang::t("Keep a dated copy on this PC"), Button(crate::lang::t("Back up"))),
                row("recover_backup", "\u{E777}", crate::lang::t("Restore backup"), crate::lang::t("A backup is also made before applying any profile, preset or import"), Button(crate::lang::t("Restore"))),
                row("export_settings", "\u{E898}", crate::lang::t("Export settings"), crate::lang::t("Includes personal paths and launch arguments. Keep the file private."), Button(crate::lang::t("Export"))),
                row("import_settings", "\u{E896}", crate::lang::t("Import settings"), crate::lang::t("Choose a trusted export or a full config.json"), Button(crate::lang::t("Import"))),
            ]},
        ]}
    }

    fn about_page(&self) -> Page {
        Page {
            cards: Vec::new(),
            sections: vec![
                Section {
                    header: None,
                    rows: vec![row("about", "\u{E946}", &crate::lang::tf("Not Another Dock {}", &[&(env!("CARGO_PKG_VERSION"))]), crate::lang::t("A lightweight dock for Windows"), Note)],
                },
                Section {
                    header: Some(crate::lang::t("Updates")),
                    rows: if cfg!(feature = "store") {
                        vec![row("store_updates", "\u{E896}", crate::lang::t("Microsoft Store updates"), crate::lang::t("Manage Not Another Dock updates in the Microsoft Store"), Note)]
                    } else { vec![
                        row(
                            "auto_update",
                            "\u{E896}",
                            crate::lang::t("Automatic updates"),
                            crate::lang::t("Download updates in the background and install them when you're away"),
                            Toggle,
                        ),
                        row("check_update", "\u{E895}", crate::lang::t("Check for updates"), &crate::update::status_text(), Button(crate::lang::t("Check now"))),
                    ] },
                },
                Section {
                    header: Some(crate::lang::t("Diagnostics")),
                    rows: {
                        use crate::diagnostics::Delivery;
                        let (recording, has_report, delivery) = crate::diagnostics::status();
                        let can_send = crate::diagnostics::delivery_available();
                        let report_status = match delivery {
                            Delivery::Sending => crate::lang::t("Sending the support log…"),
                            Delivery::Partial => crate::lang::t("Part of the report was sent. Remaining events are queued for retry."),
                            Delivery::Sent => crate::lang::t("Last batch sent to the private GitHub inbox."),
                            Delivery::Failed => crate::lang::t("Delivery could not be confirmed. The dock will retry automatically."),
                            Delivery::Idle => crate::lang::t("Review the report before sharing it."),
                        };
                        let (description, button) = match (can_send, recording) {
                            (true, true) => (crate::lang::t("Automatically reports detected problems, memory usage and a random session ID. Stays on until you turn it off."), crate::lang::t("Turn off")),
                            (true, false) => (crate::lang::t("Send versions, events, memory, errors, crash locations and a random session ID to a private GitHub inbox. No screenshots or typed text."), crate::lang::t("Opt in")),
                            (false, true) => (crate::lang::t("Recording. Reproduce the issue in Not Another Dock."), crate::lang::t("Stop")),
                            (false, false) => (crate::lang::t("Start a local support log. It is cleared when Not Another Dock quits."), crate::lang::t("Start")),
                        };
                        let mut rows = vec![
                            row("diagnostics_record", "\u{E9D9}",
                                if can_send { crate::lang::t("Send diagnostics automatically") } else { crate::lang::t("Record diagnostics") },
                                description, Button(button)),
                            Row {
                                enabled: has_report,
                                ..row("diagnostics_copy", "\u{E8C8}", crate::lang::t("Copy support log"), report_status, Button(crate::lang::t("Copy")))
                            },
                        ];
                        if !can_send {
                            rows.push(Row {
                                enabled: recording,
                                ..row("diagnostics_discard", "\u{E74D}", crate::lang::t("Discard recording"), crate::lang::t("Clear the current recording without sending a report."), Button(crate::lang::t("Discard")))
                            });
                        }
                        rows
                    },
                },
                Section {
                    header: Some(crate::lang::t("More")),
                    rows: vec![
                        row("setup", "\u{E8FC}", crate::lang::t("Run setup again"), crate::lang::t("The short guide from the first start: look, taskbar and extras"), Button(crate::lang::t("Open"))),
                        row("open_file", "\u{E8E5}", crate::lang::t("Settings file"), crate::lang::t("Every option, including your pinned apps, is in config.json"), Button(crate::lang::t("Open"))),
                        row("quit", "\u{E7E8}", crate::lang::t("Quit Not Another Dock"), crate::lang::t("The Windows taskbar comes back"), Button(crate::lang::t("Quit"))),
                    ],
                },
            ],
        }
    }
}

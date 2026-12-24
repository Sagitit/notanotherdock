# TEMPORARY: lets the film compare variants and look at the unrecorded glass.
def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert s.count(a) == 1, (p, a, s.count(a)); open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b))
sub(r"src\dock\pour.rs", "    let middle = POINT", '    if std::env::var("POUR").is_ok_and(|v| v == "off") { return None; }\n    let middle = POINT')
sub(r"src\dock.rs", "        scene.Children()?.InsertAtTop(&apps)?;\n", '''        scene.Children()?.InsertAtTop(&apps)?;
        if std::env::var("POUR").is_ok_and(|v| v == "front") {
            let pour = pour::layer(self.hwnd, &root, self.visuals.plate_tmp.as_ref().unwrap_or(&plate), radius, &axis_matrix(self.cfg.layout.dock_edge, self.depth() as f32, false))?;
            whole.Children()?.InsertAtTop(&pour)?;
        }
'''.replace("self.visuals.plate_tmp.as_ref().unwrap_or(&plate)", "&plate"))
sub(r"src\liquid.rs", "            let item: GraphicsCaptureItem = factory_interop()?", '''            if !shown {
                let w = hwnd.0 as isize;
                std::thread::spawn(move || { let mut was = false; loop {
                    let peek = std::path::Path::new("D:\\\\peek").exists();
                    if peek != was { was = peek; let _ = SetWindowDisplayAffinity(HWND(w as *mut _), if peek { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE }); }
                    std::thread::sleep(std::time::Duration::from_millis(4));
                } });
            }
            let item: GraphicsCaptureItem = factory_interop()?''')

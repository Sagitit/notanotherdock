def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
# TEMPORARY: where Settings' rows are on screen.
sub("src/settings.rs", "        self.rows.placed = placed;\n", '''        {
            let mut out = String::new();
            for p in &placed {
                let mut at = POINT { x: ((p.ctl.left + p.ctl.right) / 2.0) as i32, y: ((p.ctl.top + p.ctl.bottom) / 2.0 - self.navigation.scroll) as i32 };
                unsafe { let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut at); }
                out += &format!("{}|{}|{}\\n", p.row.key, at.x, at.y);
            }
            let _ = std::fs::write("D:\\\\rows.txt", out);
        }
        self.rows.placed = placed;
''')

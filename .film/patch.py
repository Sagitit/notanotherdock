def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/dock/widget_strip.rs", "    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {\n", '''    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        let mut at = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
        let _ = std::fs::write("D:\\\\parts.txt", self.strip.slots.iter().zip(&self.layout.widget_left).map(|(s, x)| format!("{:?}|{}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, at.top, at.left + (*x + s.state.w) as i32, at.bottom)).collect::<String>());
''')
sub("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) {
        let set = std::env::var("DEVS").unwrap_or_default();
        return Some(set.split(',').filter_map(|d| { let mut f = d.split(':'); let (n, p, c) = (f.next()?, f.next()?.parse().ok()?, f.next()? == "1");
            Some(Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: kind(n), hidden: false }) }).collect());
    }''')

sub("src/topbar.rs", "        self.parts = parts;\n", """        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let _ = std::fs::write("D:\\\\bar.txt", parts.iter().filter_map(|p| if let Part::Widget(id) = p.0 { Some(format!("{:?}|{}|{}\\n", id, at.left + (p.1.left + p.1.right) as i32 / 2, (at.top + at.bottom) / 2)) } else { None }).collect::<String>());
        }
        self.parts = parts;
""")

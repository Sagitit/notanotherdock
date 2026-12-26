def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/dock/widget_strip.rs", "    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {\n", '''    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        let mut at = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
        let _ = std::fs::write("D:\\\\parts.txt", self.strip.slots.iter().zip(&self.layout.widget_left).map(|(s, x)| format!("{:?}|{}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, at.top, at.left + (*x + s.state.w) as i32, at.bottom)).collect::<String>());
''')
sub("src/widgets/bluetooth.rs", "pub fn connected() -> Vec<Found> {\n", '''pub fn connected() -> Vec<Found> {
    if std::env::var("BT").is_ok() {
        return vec![Found { address: 1, name: "MX Master 3S".into(), kind: Kind::Mouse, percent: Some(64) }, Found { address: 2, name: "Pixel Buds".into(), kind: Kind::Headset, percent: None }];
    }
''')
sub("src/settings.rs", "                page: 0,\n                sub: Some(first_tab(0)),", """                page: if std::env::var("PAGE").is_ok() { WIDGETS_PAGE } else { 0 },
                sub: if std::env::var("PAGE").is_ok() { Some(4) } else { Some(first_tab(0)) },""")

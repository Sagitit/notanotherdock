# TEMPORARY, run in CI only: the other choice, where nothing turns light over a bright wallpaper.
import pathlib
f = pathlib.Path("src/config.rs"); t = f.read_bytes().decode()
old = 'let pale = pale && self.appearance.background_color.trim().eq_ignore_ascii_case("liquid");'
assert t.count(old) == 1
f.write_bytes(t.replace(old, "let pale = false && pale;").encode())

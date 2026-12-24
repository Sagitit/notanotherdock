from tkit import *
import sys
glass = sys.argv[1]; paper(); out = r"D:\out\sets" + glass
base_ = look(background_color=glass) if glass != "liquid" else look()
p = start("after", out, **base_); time.sleep(5); r = settings(out); say("settings at", r)
SKIP = {"startup", "startup_mode", "display", "auto_update", "check_update", "codex_usage_setup", "claude_usage_setup", "search_index", "addon_folder", "search_excluded_folders", "diagnostics_record", "diagnostics_copy", "diagnostics_discard", "setup", "open_file", "quit", "save_profile", "load_profile", "export_settings", "import_settings", "search_reset_learning", "search_reset_files", "addon_create", "background", "remove_exclusion", "recover_backup", "back_up", "preset_compact", "preset_focus", "preset_side", "store_startup"}
seen = {}
def try_row(key_, kind):
    if key_ in SKIP: return
    r, raw = show_row(key_)
    if not r: say("row went away", key_); return
    if raw[7] != "true": say("greyed", key_); return
    c0 = cfg(); cx, cy = (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
    if kind == "toggle":
        sw = r[2] - 18; at(sw, cy); down(); time.sleep(.25); c1 = cfg(); check(f"{key_}: switch changes a setting", c1 != c0, [q for q in c1 if c1[q] != c0.get(q)])
        r2, raw2 = show_row(key_); at(r2[2] - 18, (r2[1] + r2[3]) // 2) if r2 else None; down(); time.sleep(.25); c2 = cfg(); back = [q for q in c2 if c2[q] != c0.get(q, c2[q])]; check(f"{key_}: and back", not back, (back, "filled in: ", [(q, c2[q]) for q in c2 if q not in c0]))
    elif kind == "slider":
        drag((r[0] + (r[2] - r[0]) // 2, cy), (r[0] + (r[2] - r[0]) * 4 // 5, cy)); c1 = cfg(); at(r[0] + (r[2] - r[0]) // 3, cy); down(); c2 = cfg(); check(f"{key_}: slider changes a setting", c1 != c0 or c2 != c1, [(q, c0.get(q), c1[q], c2[q]) for q in c1 if c1[q] != c0.get(q) or c2[q] != c1[q]])
    elif kind.startswith("choice"):
        opts = kind[7:].split(","); got = []
        if key_ in ("icon_style", "widget_style"):
            w = (r[2] - r[0]) // max(1, len(opts))
            for i in range(len(opts)): at(r[0] + w * i + w // 2, cy); down(); got.append(cfg().get(key_)); 
            say(key_, "by picture:", got); return
        for i in range(len(opts)):
            r, _ = show_row(key_); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.3); m = [q for q in menu() if q[0].startswith("item")]
            if not menu_up() or len(m) <= i: check(f"{key_}: list opens", False, (menu_up(), m)); break
            q = m[i][1]; at(int((q[0] + q[2]) / 2), int((q[1] + q[3]) / 2)); down(); time.sleep(.3); got.append(json.dumps({q: v for q, v in cfg().items() if v != c0.get(q)}))
        check(f"{key_}: each choice is a different setting", len(set(got)) >= len(opts), got)
    alive(p, key_) if p.poll() is not None else None
def go(i, name):
    todo = [(r[1], r[6]) for r in rows() if r[0] == "row"]; pic(f"p{i}-{name}", rect("HarborDockSettings"))
    for key_, kind in todo:
        if key_ in seen: continue
        seen[key_] = 1
        try: try_row(key_, kind)
        except Exception as e: check(f"{key_}: script", False, traceback.format_exc()[-400:].replace("\n", " // "))
        if menu_up(): esc(2)
        if not rect("HarborDockSettings") or not visible("HarborDockSettings"): say("Settings closed by", key_); settings(out); return False
    return True
half = sys.argv[2]
for i in ((0, 1) if half == "a" else (2, 3, 4, 5, 6, 7, 8)):
    conf(**base_); page(i); tabs = [r[1] for r in rows() if r[0] == "tab"]
    if tabs:
        for t in tabs:
            try: conf(**base_); page(i); tab(t)
            except Exception: check(f"tab {t}", False, traceback.format_exc()[-300:].replace("\n", " // ")); continue
            go(i, t.replace(" ", ""))
    else:
        go(i, "page")
        # Cards that open a page of their own.
        for q in [r[1] for r in rows() if r[0] == "row" and r[6] == "open"]:
            page(i); r, _ = show_row(q); at(r[0] - 260, (r[1] + r[3]) // 2) if r else None; down(); time.sleep(.6); go(i, q); 
conf(**base_); time.sleep(1); off(); pic("desktop-after"); say("after everything", stat(p)); done(p, out)

//! The minimize effect, on the dock's own glass.
//!
//! The effect plays in a window of its own just under the dock, so the dock's glass would hide it
//! from the dock's edge on: a window would seem to come out of the dock, not out of its icon. The
//! dock shows the same moving picture between its glass and its icons, down to the icon.
use super::*;
use windows::Foundation::Numerics::Matrix4x4;

thread_local! {
    /// Where in each dock the effect shows. What's in there is placed in pixels of the dock's window.
    static GLASS: std::cell::RefCell<HashMap<isize, ContainerVisual>> = std::cell::RefCell::new(HashMap::new());
}

/// Back from pixels of the dock's window to the dock's own directions and scale (`m`).
fn undo(m: &Matrix4x4) -> Matrix4x4 {
    let det = m.M11 * m.M22 - m.M12 * m.M21;
    let (a, b, c, d) = (m.M22 / det, -m.M12 / det, -m.M21 / det, m.M11 / det);
    Matrix4x4 { M11: a, M12: b, M21: c, M22: d, M33: 1.0, M44: 1.0, M41: -(m.M41 * a + m.M42 * c), M42: -(m.M41 * b + m.M42 * d), ..Default::default() }
}

/// The dock's direction or scale changed.
pub(super) fn turn(dock: HWND, m: &Matrix4x4) {
    GLASS.with(|g| {
        if let Some(inside) = g.borrow().get(&(dock.0 as isize)) {
            let _ = inside.SetTransformMatrix(undo(m));
        }
    });
}

pub(super) fn forget(dock: HWND) {
    GLASS.with(|g| g.borrow_mut().remove(&(dock.0 as isize)));
}

/// A layer for the effect, the shape of the glass (`plate`, with corners of radius `r`).
pub(super) fn layer(dock: HWND, root: &ContainerVisual, plate: &ContainerVisual, r: f32, m: &Matrix4x4) -> Result<ContainerVisual> {
    let c = root.Compositor()?;
    let follow = |target: &CompositionObject, prop: &str, expr: &str| -> Result<()> {
        let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
        ex.SetReferenceParameter(h!("p"), plate)?;
        ex.SetReferenceParameter(h!("w"), root)?;
        target.StartAnimation(&HSTRING::from(prop), &ex)
    };
    let shape = c.CreateContainerVisual()?;
    follow(&shape.cast()?, "Offset", "p.Offset")?;
    let round = v2(r, r);
    let clip = c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, 0.0, 0.0, round, round, round, round)?;
    follow(&clip.cast()?, "Right", "p.Size.X")?;
    follow(&clip.cast()?, "Bottom", "p.Size.Y")?;
    shape.SetClip(&clip)?;
    // The effect stays where it is on the screen, however the glass moves.
    let inside = c.CreateContainerVisual()?;
    inside.SetTransformMatrix(undo(m))?;
    follow(&inside.cast()?, "Offset", "-(p.Offset + w.Offset)")?;
    shape.Children()?.InsertAtTop(&inside)?;
    GLASS.with(|g| g.borrow_mut().insert(dock.0 as isize, inside));
    Ok(shape)
}

/// The effect on a dock's glass, for as long as this is kept.
pub(crate) struct Pour(SpriteVisual);

impl Drop for Pour {
    fn drop(&mut self) {
        if let Ok(parent) = self.0.Parent() {
            let _ = parent.Children().and_then(|kids| kids.Remove(&self.0));
        }
    }
}

/// Shows `effect`, whose top left corner is at `at` on the screen, on the glass of the dock with
/// the icon at `icon`. Returns the picture, to fade in and out.
pub(crate) fn onto_glass(effect: &Visual, at: (i32, i32), icon: RECT) -> Option<(Pour, SpriteVisual)> {
    let middle = POINT { x: (icon.left + icon.right) / 2, y: (icon.top + icon.bottom) / 2 };
    GLASS.with(|g| {
        let docks = g.borrow();
        let (inside, area) = docks.iter().find_map(|(&dock, inside)| {
            let dock = HWND(dock as *mut _);
            let mut r = RECT::default();
            unsafe { GetWindowRect(dock, &mut r).ok()? };
            (unsafe { IsWindowVisible(dock) }.as_bool() && unsafe { PtInRect(&r, middle) }.as_bool()).then_some((inside, r))
        })?;
        let show = || -> Result<SpriteVisual> {
            let c = inside.Compositor()?;
            let size = v2((area.right - area.left) as f32, (area.bottom - area.top) as f32);
            let part = c.CreateVisualSurface()?;
            part.SetSourceVisual(effect)?;
            part.SetSourceOffset(v2((area.left - at.0) as f32, (area.top - at.1) as f32))?;
            part.SetSourceSize(size)?;
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetBrush(&c.CreateSurfaceBrushWithSurface(&part)?)?;
            sprite.SetSize(size)?;
            inside.Children()?.InsertAtTop(&sprite)?;
            Ok(sprite)
        };
        show().ok().map(|sprite| (Pour(sprite.clone()), sprite))
    })
}

#[test]
fn undo_turns_a_docks_directions_back() {
    use config::Edge;
    for (edge, scale) in [(Edge::Bottom, 1.0), (Edge::Left, 1.0), (Edge::Right, 1.0), (Edge::Left, 0.7), (Edge::Right, 0.7)] {
        let mut m = axis_matrix(edge, 160.0, false);
        m.M12 *= scale;
        m.M21 *= scale;
        if edge == Edge::Left { m.M41 *= scale }
        if edge == Edge::Right { m.M41 = 160.0 * (1.0 - scale) }
        let put = |m: &Matrix4x4, x: f32, y: f32| (x * m.M11 + y * m.M21 + m.M41, x * m.M12 + y * m.M22 + m.M42);
        let (x, y) = put(&m, 210.0, 40.0);
        let (x, y) = put(&undo(&m), x, y);
        assert!((x - 210.0).abs() < 0.01 && (y - 40.0).abs() < 0.01, "{edge:?} {scale}: {x}, {y}");
    }
}

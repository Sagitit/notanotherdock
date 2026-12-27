//! What screen readers see: a window's nodes through UI Automation.
#![allow(non_upper_case_globals)] // (Windows names its constants its own way.)

use super::{Act, Kind, Node, Role, ask, focused, node, nodes, state, surface};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};
use windows::core::*;

pub fn answer(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp.0 as i32 != UiaRootObjectId {
        return None;
    }
    let root: IRawElementProviderSimple = Element { hwnd, key: None }.into();
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &root) })
}

fn listening() -> bool {
    unsafe { UiaClientsAreListening() }.as_bool()
}

fn simple(hwnd: HWND, key: Option<u64>) -> IRawElementProviderSimple {
    Element { hwnd, key }.into()
}

pub fn focus_moved(hwnd: HWND, key: u64) {
    if listening() {
        unsafe {
            let _ = UiaRaiseAutomationEvent(&simple(hwnd, Some(key)), UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Tells of what an action changed.
pub fn changed(hwnd: HWND, before: &Node, after: &Node) {
    if !listening() {
        return;
    }
    let at = simple(hwnd, Some(after.key));
    let tell = |property: UIA_PROPERTY_ID, was: VARIANT, now: VARIANT| unsafe {
        let _ = UiaRaiseAutomationPropertyChangedEvent(&at, property, &was, &now);
    };
    let toggled = |on: bool| VARIANT::from(if on { ToggleState_On.0 } else { ToggleState_Off.0 });
    if let (Some(a), Some(b)) = (before.on, after.on)
        && a != b
    {
        match after.role {
            Role::Tab | Role::Choice => unsafe {
                if b {
                    let _ = UiaRaiseAutomationEvent(&at, UIA_SelectionItem_ElementSelectedEventId);
                }
            },
            _ => tell(UIA_ToggleToggleStatePropertyId, toggled(a), toggled(b)),
        }
    }
    if let (Some(a), Some(b)) = (before.range, after.range)
        && a.now != b.now
    {
        tell(UIA_RangeValueValuePropertyId, VARIANT::from(a.now), VARIANT::from(b.now));
    }
    if before.value != after.value {
        tell(UIA_ValueValuePropertyId, VARIANT::from(before.value.as_str()), VARIANT::from(after.value.as_str()));
    }
    if before.name != after.name {
        tell(UIA_NamePropertyId, VARIANT::from(before.name.as_str()), VARIANT::from(after.name.as_str()));
    }
    if before.expanded != after.expanded {
        let state = |o: Option<bool>| VARIANT::from(expand(o).0);
        tell(UIA_ExpandCollapseExpandCollapseStatePropertyId, state(before.expanded), state(after.expanded));
    }
}

/// What's in the window has changed.
pub fn layout_changed(hwnd: HWND) {
    if listening() {
        unsafe {
            let _ = UiaRaiseStructureChangedEvent(&simple(hwnd, None), StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0);
        }
    }
}

pub fn announce(hwnd: HWND, words: &str) {
    if listening() {
        unsafe {
            let _ = UiaRaiseNotificationEvent(&simple(hwnd, None), NotificationKind_ActionCompleted,
                NotificationProcessing_ImportantMostRecent, &BSTR::from(words), &BSTR::from("dock"));
        }
    }
}

/// The window is going.
pub fn gone(hwnd: HWND) {
    if listening() {
        unsafe {
            let _ = UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
        }
    }
}

fn expand(o: Option<bool>) -> ExpandCollapseState {
    match o {
        Some(true) => ExpandCollapseState_Expanded,
        Some(false) => ExpandCollapseState_Collapsed,
        None => ExpandCollapseState_LeafNode,
    }
}

fn control(role: Role, kind: Kind) -> UIA_CONTROLTYPE_ID {
    match role {
        Role::Button if kind == Kind::Menu => UIA_MenuItemControlTypeId,
        Role::Button => UIA_ButtonControlTypeId,
        Role::Toggle if kind == Kind::Menu => UIA_MenuItemControlTypeId,
        Role::Toggle => UIA_ButtonControlTypeId,
        Role::Slider => UIA_SliderControlTypeId,
        Role::Combo => UIA_ComboBoxControlTypeId,
        Role::Tab => UIA_TabItemControlTypeId,
        Role::Choice => UIA_RadioButtonControlTypeId,
        Role::MenuItem => UIA_MenuItemControlTypeId,
        Role::Edit => UIA_EditControlTypeId,
        Role::Text => UIA_TextControlTypeId,
        Role::Meter => UIA_ProgressBarControlTypeId,
    }
}

/// The window itself (`key` None) or one node of it.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IToggleProvider,
    IRangeValueProvider, IValueProvider, IExpandCollapseProvider, ISelectionItemProvider)]
struct Element {
    hwnd: HWND,
    key: Option<u64>,
}

fn unavailable() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

/// "No such thing", as UI Automation wants it said: success, with nothing.
fn none() -> Error {
    Error::empty()
}

impl Element {
    fn node(&self) -> Result<Node> {
        if !unsafe { IsWindow(self.hwnd) }.as_bool() {
            return Err(unavailable());
        }
        self.key.and_then(|k| node(self.hwnd, k)).ok_or_else(unavailable)
    }
    fn fragment(&self, key: Option<u64>) -> IRawElementProviderFragment {
        Element { hwnd: self.hwnd, key }.into()
    }
    fn act(&self, act: Act) -> Result<()> {
        let n = self.node()?;
        if !n.enabled {
            return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        // Someone is using it without the mouse: what it opens starts inside.
        state(|s| {
            s.keyboard = true;
            s.current = self.hwnd.0 as isize;
        });
        ask(self.hwnd, n.key, act);
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Element_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0))
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if self.key.is_none() {
            return Err(none());
        }
        let n = self.node()?;
        let has = match pattern {
            UIA_InvokePatternId => matches!(n.role, Role::Button | Role::MenuItem | Role::Combo | Role::Edit),
            UIA_TogglePatternId => n.role == Role::Toggle,
            UIA_RangeValuePatternId => n.range.is_some(),
            UIA_ValuePatternId => n.range.is_none() && (matches!(n.role, Role::Edit | Role::Combo) || !n.value.is_empty()),
            UIA_ExpandCollapsePatternId => n.expanded.is_some(),
            UIA_SelectionItemPatternId => matches!(n.role, Role::Tab | Role::Choice),
            _ => false,
        };
        if !has {
            return Err(none());
        }
        let me = simple(self.hwnd, self.key);
        me.cast()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Some(surface) = surface(self.hwnd) else { return Err(unavailable()) };
        let text = |s: &str| VARIANT::from(BSTR::from(s));
        let Some(_) = self.key else {
            return Ok(match property {
                UIA_NamePropertyId => text(&(surface.name)(self.hwnd)),
                UIA_ControlTypePropertyId => VARIANT::from(match surface.kind {
                    Kind::Window => UIA_PaneControlTypeId.0,
                    Kind::Toolbar => UIA_ToolBarControlTypeId.0,
                    Kind::Menu => UIA_MenuControlTypeId.0,
                    Kind::Panel => UIA_PaneControlTypeId.0,
                    Kind::Dialog => UIA_PaneControlTypeId.0,
                }),
                UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
                _ => VARIANT::default(),
            });
        };
        let n = self.node()?;
        Ok(match property {
            UIA_NamePropertyId => text(&n.name),
            UIA_HelpTextPropertyId if !n.help.is_empty() => text(&n.help),
            UIA_ControlTypePropertyId => VARIANT::from(control(n.role, surface.kind).0),
            UIA_AutomationIdPropertyId => text(&format!("{:x}", n.key)),
            UIA_IsEnabledPropertyId => VARIANT::from(n.enabled),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(n.focusable()),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(focused(self.hwnd) == Some(n.key)),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => VARIANT::from(offscreen(self.hwnd, &n)),
            UIA_HeadingLevelPropertyId if n.heading => VARIANT::from(HeadingLevel2.0),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        match self.key {
            None => unsafe { UiaHostProviderFromHwnd(self.hwnd) },
            Some(_) => Err(none()),
        }
    }
}

fn offscreen(hwnd: HWND, n: &Node) -> bool {
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return true;
    }
    let mut mid = POINT { x: (n.rect.left + n.rect.right) / 2, y: (n.rect.top + n.rect.bottom) / 2 };
    let mut client = RECT::default();
    unsafe {
        let _ = ScreenToClient(hwnd, &mut mid);
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    mid.x < client.left || mid.x >= client.right || mid.y < client.top || mid.y >= client.bottom
}

impl IRawElementProviderFragment_Impl for Element_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let list = nodes(self.hwnd);
        let to = match (self.key, direction) {
            (None, NavigateDirection_FirstChild) => list.first().map(|n| Some(n.key)),
            (None, NavigateDirection_LastChild) => list.last().map(|n| Some(n.key)),
            (Some(_), NavigateDirection_Parent) => Some(None),
            (Some(k), NavigateDirection_NextSibling) => {
                list.iter().position(|n| n.key == k).and_then(|i| list.get(i + 1)).map(|n| Some(n.key))
            }
            (Some(k), NavigateDirection_PreviousSibling) => {
                list.iter().position(|n| n.key == k).and_then(|i| i.checked_sub(1)).and_then(|i| list.get(i)).map(|n| Some(n.key))
            }
            _ => None,
        };
        to.map(|k| self.fragment(k)).ok_or_else(none)
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let Some(key) = self.key else { return Err(none()) };
        let parts = [UiaAppendRuntimeId as i32, (key >> 32) as i32, key as i32];
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, parts.len() as u32);
            if array.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (i, v) in parts.iter().enumerate() {
                SafeArrayPutElement(array, &(i as i32), v as *const i32 as *const _)?;
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        if self.key.is_none() {
            // (The window's own comes from its handle.)
            return Ok(UiaRect::default());
        }
        let r = self.node()?.rect;
        Ok(UiaRect { left: r.left as f64, top: r.top as f64, width: (r.right - r.left) as f64, height: (r.bottom - r.top) as f64 })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Err(none())
    }

    fn SetFocus(&self) -> Result<()> {
        if let Some(k) = self.key {
            let n = self.node()?;
            if n.focusable() {
                state(|s| s.keyboard = true);
                super::set_focus(self.hwnd, k);
                ask(self.hwnd, k, Act::Show);
            }
        }
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Element { hwnd: self.hwnd, key: None }.into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Element_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (x, y) = (x as i32, y as i32);
        // The last drawn is on top.
        nodes(self.hwnd)
            .iter()
            .rev()
            .find(|n| x >= n.rect.left && x < n.rect.right && y >= n.rect.top && y < n.rect.bottom)
            .map(|n| self.fragment(Some(n.key)))
            .ok_or_else(none)
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        focused(self.hwnd).map(|k| self.fragment(Some(k))).ok_or_else(none)
    }
}

impl IInvokeProvider_Impl for Element_Impl {
    fn Invoke(&self) -> Result<()> {
        self.act(Act::Press)
    }
}

impl IToggleProvider_Impl for Element_Impl {
    fn Toggle(&self) -> Result<()> {
        self.act(Act::Press)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.node()?.on == Some(true) { ToggleState_On } else { ToggleState_Off })
    }
}

impl IRangeValueProvider_Impl for Element_Impl {
    fn SetValue(&self, val: f64) -> Result<()> {
        self.act(Act::Set(val))
    }
    fn Value(&self) -> Result<f64> {
        self.node()?.range.map(|r| r.now).ok_or_else(unavailable)
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(BOOL::from(!self.node()?.enabled))
    }
    fn Maximum(&self) -> Result<f64> {
        self.node()?.range.map(|r| r.max).ok_or_else(unavailable)
    }
    fn Minimum(&self) -> Result<f64> {
        self.node()?.range.map(|r| r.min).ok_or_else(unavailable)
    }
    fn LargeChange(&self) -> Result<f64> {
        self.node()?.range.map(|r| r.step).ok_or_else(unavailable)
    }
    fn SmallChange(&self) -> Result<f64> {
        self.node()?.range.map(|r| r.step).ok_or_else(unavailable)
    }
}

impl IValueProvider_Impl for Element_Impl {
    fn SetValue(&self, val: &PCWSTR) -> Result<()> {
        let text = unsafe { val.to_string() }.unwrap_or_default();
        self.act(Act::Text(text))
    }
    fn Value(&self) -> Result<BSTR> {
        Ok(BSTR::from(self.node()?.value))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(BOOL::from(self.node()?.role != Role::Edit))
    }
}

impl IExpandCollapseProvider_Impl for Element_Impl {
    fn Expand(&self) -> Result<()> {
        if self.node()?.expanded == Some(false) { self.act(Act::Press) } else { Ok(()) }
    }
    fn Collapse(&self) -> Result<()> {
        if self.node()?.expanded == Some(true) { self.act(Act::Press) } else { Ok(()) }
    }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        Ok(expand(self.node()?.expanded))
    }
}

impl ISelectionItemProvider_Impl for Element_Impl {
    fn Select(&self) -> Result<()> {
        self.act(Act::Press)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.act(Act::Press)
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(BOOL::from(self.node()?.on == Some(true)))
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(simple(self.hwnd, None))
    }
}

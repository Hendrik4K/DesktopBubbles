//! Bedienungshilfen (UI Automation): Bildschirmleser und Fernbedienung sehen dieselben Elemente wie im Original.
//! Nichts davon läuft, solange kein Hilfsprogramm fragt; auch die Bibliothek von Windows wird erst dann geladen.
#![allow(non_upper_case_globals)] // Namen von Windows in `match`
use super::gfx::Rect;
use super::run;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{ManuallyDrop, transmute};
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
use windows::core::{BOOL, BSTR, Error, HRESULT, IUnknown, IUnknownImpl, Interface, PCSTR, PCWSTR, Result, implement, s, w};

/// Name und laufende Nummer eines Bedienelements
pub type Id = (&'static str, usize);
#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    /// Nur für die Maus da
    None,
    Text,
    Button,
    Check(bool),
    Slider { value: f64, min: f64, max: f64, step: f64, large: f64 },
    Combo { text: String, open: bool },
    List,
    /// Eintrag einer Liste; der gewählte trägt `true`.
    Item(bool),
    Edit(String),
    Custom,
    Menu { checked: bool, sub: Option<bool> },
}
impl Role {
    fn kind(&self) -> UIA_CONTROLTYPE_ID {
        match self {
            Role::None | Role::Custom => UIA_CustomControlTypeId,
            Role::Text => UIA_TextControlTypeId,
            Role::Button => UIA_ButtonControlTypeId,
            Role::Check(_) => UIA_CheckBoxControlTypeId,
            Role::Slider { .. } => UIA_SliderControlTypeId,
            Role::Combo { .. } => UIA_ComboBoxControlTypeId,
            Role::List => UIA_ListControlTypeId,
            Role::Item(_) => UIA_ListItemControlTypeId,
            Role::Edit(_) => UIA_EditControlTypeId,
            Role::Menu { .. } => UIA_MenuItemControlTypeId,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Part {
    pub id: Id,
    pub parent: Option<Id>,
    pub role: Role,
    pub name: String,
    pub help: String,
    /// Bildschirmpixel
    pub r: Rect,
    pub hidden: bool,
    pub enabled: bool,
    pub focus: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Press,
    Set(f64),
    Fill(String),
    Expand(bool),
}
/// Ein Fenster, das seine Bedienelemente nennt
pub trait Source {
    fn window(&self) -> HWND;
    fn parts(&self) -> Vec<Part>;
    fn focused(&self) -> Option<Id>;
    fn aim(self: Rc<Self>, id: Id);
    fn perform(self: Rc<Self>, id: Id, deed: Deed);
    /// 0 überlässt die Art des Fensters Windows.
    fn kind(&self) -> UIA_CONTROLTYPE_ID {
        UIA_CONTROLTYPE_ID(0)
    }
    /// Bekommt dieses Fenster gerade die Tasten?
    fn active(&self) -> bool {
        unsafe { GetFocus() == self.window() }
    }
}

// ---------------------------------------------------------------- Bibliothek
type Raw = *mut c_void;
struct Api {
    answer: unsafe extern "system" fn(HWND, WPARAM, LPARAM, Raw) -> LRESULT,
    host: unsafe extern "system" fn(HWND, *mut Raw) -> HRESULT,
    event: unsafe extern "system" fn(Raw, UIA_EVENT_ID) -> HRESULT,
    change: unsafe extern "system" fn(Raw, UIA_PROPERTY_ID, ManuallyDrop<VARIANT>, ManuallyDrop<VARIANT>) -> HRESULT,
    structure: unsafe extern "system" fn(Raw, StructureChangeType, *mut i32, i32) -> HRESULT,
}
thread_local! {
    static API: Option<Api> = load();
    static HEARD: Cell<bool> = const { Cell::new(false) };
    static LAST: RefCell<HashMap<isize, Last>> = RefCell::default();
}
fn load() -> Option<Api> {
    unsafe {
        let m = LoadLibraryExW(w!("uiautomationcore.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let get = |name: PCSTR| GetProcAddress(m, name);
        Some(Api {
            answer: transmute::<unsafe extern "system" fn() -> isize, _>(get(s!("UiaReturnRawElementProvider"))?),
            host: transmute::<unsafe extern "system" fn() -> isize, _>(get(s!("UiaHostProviderFromHwnd"))?),
            event: transmute::<unsafe extern "system" fn() -> isize, _>(get(s!("UiaRaiseAutomationEvent"))?),
            change: transmute::<unsafe extern "system" fn() -> isize, _>(get(s!("UiaRaiseAutomationPropertyChangedEvent"))?),
            structure: transmute::<unsafe extern "system" fn() -> isize, _>(get(s!("UiaRaiseStructureChangedEvent"))?),
        })
    }
}
/// Hat schon einmal ein Hilfsprogramm gefragt?
pub fn heard() -> bool {
    HEARD.with(Cell::get)
}
/// Antwort auf WM_GETOBJECT; `None`, wenn die Frage etwas anderes meint oder das Fenster nichts zu sagen hat.
pub fn answer(h: HWND, wp: WPARAM, lp: LPARAM, source: impl FnOnce() -> Option<Rc<dyn Source>>) -> Option<LRESULT> {
    if lp.0 as i32 != UiaRootObjectId {
        return None;
    }
    API.with(|api| {
        let api = api.as_ref()?;
        HEARD.with(|x| x.set(true));
        let source = source()?;
        let root: IRawElementProviderSimple = Root { window: h, source: Rc::downgrade(&source) }.into();
        Some(unsafe { (api.answer)(h, wp, lp, root.as_raw()) })
    })
}
/// Ein Fenster geht zu: Windows gibt die Verweise darauf frei.
pub fn gone(h: HWND) {
    if !heard() {
        return;
    }
    LAST.with(|l| l.borrow_mut().remove(&(h.0 as isize)));
    API.with(|api| {
        if let Some(api) = api {
            unsafe {
                (api.answer)(h, WPARAM(0), LPARAM(0), std::ptr::null_mut());
            }
        }
    });
}

// ---------------------------------------------------------------- Meldungen
#[derive(Clone, PartialEq, Default)]
struct Last {
    ids: Vec<Id>,
    focus: Option<(Id, Option<Role>, String)>,
}
/// Nach dem Zeichnen: meldet, was sich für ein Hilfsprogramm geändert hat.
pub fn notice(source: Rc<dyn Source>) {
    if !heard() {
        return;
    }
    let h = source.window();
    let parts = source.parts();
    let focus = source.focused().filter(|_| source.active()).map(|id| {
        let p = parts.iter().find(|p| p.id == id);
        (id, p.map(|p| p.role.clone()), p.map(|p| p.name.clone()).unwrap_or_default())
    });
    let next = Last { ids: parts.iter().map(|p| p.id).collect(), focus };
    let old = LAST.with(|l| l.borrow_mut().insert(h.0 as isize, next.clone()));
    if old.as_ref() == Some(&next) {
        return;
    }
    let source = Rc::downgrade(&source);
    // Erst im nächsten Umlauf: Ein Hilfsprogramm fragt beim Empfang gleich zurück.
    run::post(move || API.with(|api| if let Some(api) = api { tell(api, h, source, old, next) }));
}
fn tell(api: &Api, h: HWND, source: Weak<dyn Source>, old: Option<Last>, next: Last) {
    if source.upgrade().is_none() {
        return;
    }
    unsafe {
        if old.as_ref().is_some_and(|o| o.ids != next.ids) {
            let root: IRawElementProviderSimple = Root { window: h, source: source.clone() }.into();
            let _ = (api.structure)(root.as_raw(), StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0);
        }
        let Some((id, role, name)) = next.focus else { return };
        let node: IRawElementProviderSimple = Node { window: h, source, id }.into();
        let Some((_, was, called)) = old.and_then(|o| o.focus).filter(|f| f.0 == id) else {
            let _ = (api.event)(node.as_raw(), UIA_AutomationFocusChangedEventId);
            return;
        };
        let change = |property: UIA_PROPERTY_ID, from: VARIANT, to: VARIANT| {
            let (from, to) = (ManuallyDrop::new(from), ManuallyDrop::new(to));
            let _ = (api.change)(node.as_raw(), property, ManuallyDrop::new(std::ptr::read(&*from)), ManuallyDrop::new(std::ptr::read(&*to)));
            (ManuallyDrop::into_inner(from), ManuallyDrop::into_inner(to));
        };
        if called != name {
            change(UIA_NamePropertyId, called.as_str().into(), name.as_str().into());
        }
        match (was, role) {
            (Some(Role::Check(a)), Some(Role::Check(b))) if a != b => change(UIA_ToggleToggleStatePropertyId, toggle(a).0.into(), toggle(b).0.into()),
            (Some(Role::Slider { value: a, .. }), Some(Role::Slider { value: b, .. })) if a != b => change(UIA_RangeValueValuePropertyId, a.into(), b.into()),
            (Some(Role::Edit(a)), Some(Role::Edit(b))) if a != b => change(UIA_ValueValuePropertyId, a.as_str().into(), b.as_str().into()),
            (Some(Role::Combo { text: a, open: c }), Some(Role::Combo { text: b, open: d })) => {
                if a != b {
                    change(UIA_ValueValuePropertyId, a.as_str().into(), b.as_str().into());
                }
                if c != d {
                    change(UIA_ExpandCollapseExpandCollapseStatePropertyId, spread(c).0.into(), spread(d).0.into());
                }
            }
            _ => {}
        }
    }
}
fn toggle(on: bool) -> ToggleState {
    if on { ToggleState_On } else { ToggleState_Off }
}
fn spread(open: bool) -> ExpandCollapseState {
    if open { ExpandCollapseState_Expanded } else { ExpandCollapseState_Collapsed }
}

// ---------------------------------------------------------------- Auskunft
fn lost() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
/// „Gibt es nicht“ ohne Fehler
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}
fn array(kind: windows::Win32::System::Variant::VARENUM, items: &[*const c_void]) -> Result<*mut SAFEARRAY> {
    unsafe {
        let a = SafeArrayCreateVector(kind, 0, items.len() as u32);
        if a.is_null() {
            return nothing();
        }
        for (i, item) in items.iter().enumerate() {
            SafeArrayPutElement(a, &(i as i32), *item)?;
        }
        Ok(a)
    }
}
fn area(r: Rect) -> UiaRect {
    UiaRect { left: r.x, top: r.y, width: r.width, height: r.height }
}
fn node(window: HWND, source: &Weak<dyn Source>, id: Id) -> IRawElementProviderFragment {
    Node { window, source: source.clone(), id }.into()
}
/// Aufrufe kommen über die Nachrichtenschleife auf den Oberflächenfaden, nie von nebenher.
const OPTIONS: ProviderOptions = ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, Agile = false)]
struct Root {
    window: HWND,
    source: Weak<dyn Source>,
}
impl Root {
    fn source(&self) -> Result<Rc<dyn Source>> {
        self.source.upgrade().ok_or_else(lost)
    }
}
impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let kind = self.source()?.kind();
        if property == UIA_ControlTypePropertyId && kind.0 != 0 {
            return Ok(kind.0.into());
        }
        if property == UIA_IsKeyboardFocusablePropertyId {
            return Ok(true.into());
        }
        Ok(VARIANT::default())
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        API.with(|api| {
            let api = api.as_ref().ok_or_else(lost)?;
            let mut p = std::ptr::null_mut();
            unsafe {
                (api.host)(self.window, &mut p).ok()?;
                if p.is_null() { nothing() } else { Ok(IRawElementProviderSimple::from_raw(p)) }
            }
        })
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let parts = self.source()?.parts();
        let mut own = parts.iter().filter(|p| p.parent.is_none());
        let id = if to == NavigateDirection_FirstChild {
            own.next()
        } else if to == NavigateDirection_LastChild {
            own.next_back()
        } else {
            None
        };
        id.map_or_else(nothing, |p| Ok(node(self.window, &self.source, p.id)))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(area(super::sys::bounds(self.window)))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let parts = self.source()?.parts();
        // Das kleinste gewinnt: Beschriftung vor Regler, Eintrag vor Liste.
        let hit = parts.iter().filter(|p| !p.hidden && p.r.contains(x, y)).min_by(|a, b| (a.r.width * a.r.height).total_cmp(&(b.r.width * b.r.height)));
        hit.map_or_else(nothing, |p| Ok(node(self.window, &self.source, p.id)))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.source()?.focused().map_or_else(nothing, |id| Ok(node(self.window, &self.source, id)))
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, IRangeValueProvider, IValueProvider, IExpandCollapseProvider, ISelectionItemProvider, ISelectionProvider, Agile = false)]
struct Node {
    window: HWND,
    source: Weak<dyn Source>,
    id: Id,
}
impl Node {
    fn source(&self) -> Result<Rc<dyn Source>> {
        self.source.upgrade().ok_or_else(lost)
    }
    fn part(&self) -> Result<Part> {
        self.source()?.parts().into_iter().find(|p| p.id == self.id).ok_or_else(lost)
    }
    fn act(&self, deed: Deed) -> Result<()> {
        if !self.part()?.enabled || !unsafe { IsWindowEnabled(self.window).as_bool() } {
            return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        self.source()?.perform(self.id, deed);
        Ok(())
    }
    fn slider(&self) -> Result<[f64; 5]> {
        match self.part()?.role {
            Role::Slider { value, min, max, step, large } => Ok([value, min, max, step, large]),
            _ => Err(lost()),
        }
    }
    fn number(&self) -> i32 {
        // Name des Elements als Zahl; Zeiger taugen nicht, gleiche Texte können doppelt vorliegen.
        self.id.0.bytes().fold(0x811C9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193)) as i32
    }
}
impl IRawElementProviderSimple_Impl for Node_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.part()?.role;
        let menu = |sub: bool| matches!(role, Role::Menu { sub: s, .. } if s.is_some() == sub);
        let fits = match pattern {
            UIA_InvokePatternId => role == Role::Button || menu(false),
            UIA_TogglePatternId => matches!(role, Role::Check(_) | Role::Menu { checked: true, .. }),
            UIA_RangeValuePatternId => matches!(role, Role::Slider { .. }),
            UIA_ValuePatternId => matches!(role, Role::Edit(_) | Role::Combo { .. }),
            UIA_ExpandCollapsePatternId => matches!(role, Role::Combo { .. }) || menu(true),
            UIA_SelectionItemPatternId => matches!(role, Role::Item(_)),
            UIA_SelectionPatternId => matches!(role, Role::List | Role::Combo { .. }),
            _ => false,
        };
        if !fits {
            return nothing();
        }
        match pattern {
            UIA_InvokePatternId => self.to_interface::<IInvokeProvider>().cast(),
            UIA_TogglePatternId => self.to_interface::<IToggleProvider>().cast(),
            UIA_RangeValuePatternId => self.to_interface::<IRangeValueProvider>().cast(),
            UIA_ValuePatternId => self.to_interface::<IValueProvider>().cast(),
            UIA_ExpandCollapsePatternId => self.to_interface::<IExpandCollapseProvider>().cast(),
            UIA_SelectionItemPatternId => self.to_interface::<ISelectionItemProvider>().cast(),
            _ => self.to_interface::<ISelectionProvider>().cast(),
        }
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let p = self.part()?;
        Ok(match property {
            UIA_ControlTypePropertyId => p.role.kind().0.into(),
            UIA_NamePropertyId => p.name.as_str().into(),
            UIA_HelpTextPropertyId => p.help.as_str().into(),
            UIA_IsEnabledPropertyId => (p.enabled && unsafe { IsWindowEnabled(self.window).as_bool() }).into(),
            UIA_IsKeyboardFocusablePropertyId => p.focus.into(),
            UIA_HasKeyboardFocusPropertyId => {
                let s = self.source()?;
                (s.active() && s.focused() == Some(self.id)).into()
            }
            UIA_IsOffscreenPropertyId => p.hidden.into(),
            UIA_IsControlElementPropertyId => true.into(),
            UIA_IsContentElementPropertyId => (p.role != Role::Text).into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRawElementProviderFragment_Impl for Node_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let parts = self.source()?.parts();
        let me = parts.iter().find(|p| p.id == self.id).ok_or_else(lost)?;
        if to == NavigateDirection_Parent {
            return match me.parent {
                Some(p) => Ok(node(self.window, &self.source, p)),
                None => Ok(Root { window: self.window, source: self.source.clone() }.into()),
            };
        }
        let children: Vec<Id> = parts.iter().filter(|p| p.parent == Some(self.id)).map(|p| p.id).collect();
        let beside: Vec<Id> = parts.iter().filter(|p| p.parent == me.parent).map(|p| p.id).collect();
        let at = beside.iter().position(|i| *i == self.id).unwrap_or(0);
        let id = if to == NavigateDirection_FirstChild {
            children.first()
        } else if to == NavigateDirection_LastChild {
            children.last()
        } else if to == NavigateDirection_NextSibling {
            beside.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|i| beside.get(i))
        };
        id.map_or_else(nothing, |id| Ok(node(self.window, &self.source, *id)))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let numbers = [UiaAppendRuntimeId as i32, self.number(), self.id.1 as i32];
        array(VT_I4, &numbers.each_ref().map(|n| (n as *const i32).cast()))
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(area(self.part()?.r))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn SetFocus(&self) -> Result<()> {
        let (s, p) = (self.source()?, self.part()?);
        unsafe {
            if p.focus && IsWindowEnabled(self.window).as_bool() {
                let _ = SetForegroundWindow(self.window);
                let _ = SetFocus(Some(self.window));
                s.aim(self.id);
            }
        }
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { window: self.window, source: self.source.clone() }.into())
    }
}
impl IInvokeProvider_Impl for Node_Impl {
    fn Invoke(&self) -> Result<()> {
        self.act(Deed::Press)
    }
}
impl IToggleProvider_Impl for Node_Impl {
    fn Toggle(&self) -> Result<()> {
        self.act(Deed::Press)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(toggle(matches!(self.part()?.role, Role::Check(true) | Role::Menu { checked: true, .. })))
    }
}
impl IRangeValueProvider_Impl for Node_Impl {
    fn SetValue(&self, to: f64) -> Result<()> {
        let [_, min, max, ..] = self.slider()?;
        if !(min..=max).contains(&to) {
            return Err(Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG));
        }
        self.act(Deed::Set(to))
    }
    fn Value(&self) -> Result<f64> {
        Ok(self.slider()?[0])
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok((!self.part()?.enabled).into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(self.slider()?[2])
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(self.slider()?[1])
    }
    fn LargeChange(&self) -> Result<f64> {
        Ok(self.slider()?[4])
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(self.slider()?[3])
    }
}
impl IValueProvider_Impl for Node_Impl {
    fn SetValue(&self, to: &PCWSTR) -> Result<()> {
        if !matches!(self.part()?.role, Role::Edit(_)) {
            return Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32)));
        }
        let text = if to.is_null() { String::new() } else { unsafe { String::from_utf16_lossy(to.as_wide()) } };
        self.act(Deed::Fill(text))
    }
    fn Value(&self) -> Result<BSTR> {
        Ok(match self.part()?.role {
            Role::Edit(t) | Role::Combo { text: t, .. } => BSTR::from(t),
            _ => BSTR::new(),
        })
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok((!matches!(self.part()?.role, Role::Edit(_))).into())
    }
}
impl IExpandCollapseProvider_Impl for Node_Impl {
    fn Expand(&self) -> Result<()> {
        self.act(Deed::Expand(true))
    }
    fn Collapse(&self) -> Result<()> {
        self.act(Deed::Expand(false))
    }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        Ok(match self.part()?.role {
            Role::Combo { open, .. } | Role::Menu { sub: Some(open), .. } => spread(open),
            _ => ExpandCollapseState_LeafNode,
        })
    }
}
impl ISelectionItemProvider_Impl for Node_Impl {
    fn Select(&self) -> Result<()> {
        self.act(Deed::Press)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.act(Deed::Press)
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok((self.part()?.role == Role::Item(true)).into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        match self.part()?.parent {
            Some(id) => Ok(Node { window: self.window, source: self.source.clone(), id }.into()),
            None => nothing(),
        }
    }
}
impl ISelectionProvider_Impl for Node_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let chosen: Vec<IRawElementProviderSimple> = self
            .source()?
            .parts()
            .iter()
            .filter(|p| p.parent == Some(self.id) && p.role == Role::Item(true))
            .map(|p| Node { window: self.window, source: self.source.clone(), id: p.id }.into())
            .collect();
        array(VT_UNKNOWN, &chosen.iter().map(|c| c.as_raw().cast_const()).collect::<Vec<_>>())
    }
    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

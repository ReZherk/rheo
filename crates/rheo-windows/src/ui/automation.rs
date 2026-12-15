// The constants of UI Automation do not follow the conventions of Rust.
#![allow(non_upper_case_globals)]

use std::ptr::null_mut;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rheo_render::{Element, Role};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    IInvokeProvider, IInvokeProvider_Impl, IRawElementProviderFragment,
    IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
    IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, NavigateDirection, NavigateDirection_FirstChild,
    NavigateDirection_LastChild, NavigateDirection_NextSibling, NavigateDirection_Parent,
    NavigateDirection_PreviousSibling, ProviderOptions, ProviderOptions_ServerSideProvider,
    ProviderOptions_UseComThreading, StructureChangeType_ChildrenInvalidated,
    UIA_AutomationFocusChangedEventId, UIA_ButtonControlTypeId, UIA_ControlTypePropertyId,
    UIA_E_ELEMENTNOTAVAILABLE, UIA_HasKeyboardFocusPropertyId, UIA_InvokePatternId,
    UIA_IsControlElementPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_NamePropertyId,
    UIA_PATTERN_ID, UIA_PROPERTY_ID, UIA_TextControlTypeId, UIA_ToolBarControlTypeId,
    UiaClientsAreListening, UiaHostProviderFromHwnd, UiaRaiseAutomationEvent,
    UiaRaiseStructureChangedEvent, UiaRect,
};
use windows::core::{BSTR, Error, HRESULT, IUnknown, Interface, Result, implement};

use super::strip::{Notice, push};

/// What screen readers can see of a window.
#[derive(Debug)]
pub(super) struct View {
    pub(super) window: isize,
    /// Top left corner, in pixels.
    pub(super) origin: (i32, i32),
    pub(super) size: (i32, i32),
    /// Pixels per unit.
    pub(super) scale: f32,
    pub(super) name: &'static str,
    pub(super) elements: Vec<Element>,
    pub(super) focused: Option<u32>,
}

pub(super) type Shared = Arc<Mutex<View>>;

/// The view, also if a thread failed while it was looking.
pub(super) fn look(view: &Shared) -> MutexGuard<'_, View> {
    view.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answer to a client that asks for the contents of a window. Calls arrive on
/// the thread of the window, unless the client does something unusual.
pub(super) fn root(view: &Shared) -> IRawElementProviderSimple {
    Root(Arc::clone(view)).into()
}

/// Tells clients that the focus is now on another element.
pub(super) fn focus_changed(view: &Shared) {
    let Some(id) = look(view).focused else {
        return;
    };
    // SAFETY: no arguments, and then a provider that is alive.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let provider: IRawElementProviderSimple = Part::new(view, id).into();
            let _ = UiaRaiseAutomationEvent(&provider, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Tells clients that the elements, or their names, are not the same.
pub(super) fn contents_changed(view: &Shared) {
    // SAFETY: as above; this kind of change needs no identifier.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let _ = UiaRaiseStructureChangedEvent(
                &root(view),
                StructureChangeType_ChildrenInvalidated,
                null_mut(),
                0,
            );
        }
    }
}

fn gone() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

/// Nothing to answer. Not a failure: the client receives a null pointer.
fn nothing() -> Error {
    Error::empty()
}

fn options() -> ProviderOptions {
    ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Root(Shared);

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(options())
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(nothing())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_NamePropertyId => VARIANT::from(BSTR::from(look(&self.0).name)),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ToolBarControlTypeId.0),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let window = look(&self.0).window;
        // SAFETY: any handle value is accepted.
        unsafe { UiaHostProviderFromHwnd(HWND(window as *mut _)) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let view = look(&self.0);
        let child = match direction {
            NavigateDirection_FirstChild => view.elements.first(),
            NavigateDirection_LastChild => view.elements.last(),
            _ => None,
        };
        let child = child.ok_or_else(nothing)?;
        Ok(Part::new(&self.0, child.id).into())
    }

    // Windows identifies the element of a window by itself.
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let view = look(&self.0);
        Ok(UiaRect {
            left: view.origin.0.into(),
            top: view.origin.1.into(),
            width: view.size.0.into(),
            height: view.size.1.into(),
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(Arc::clone(&self.0)).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let view = look(&self.0);
        let units = |pixel: f64, origin: i32| (pixel - f64::from(origin)) as f32 / view.scale;
        let point = (units(x, view.origin.0), units(y, view.origin.1));
        let mut elements = view.elements.iter();
        let found = elements.find(|element| element.area.contains(point));
        Ok(Part::new(&self.0, found.ok_or_else(nothing)?.id).into())
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focused = look(&self.0).focused.ok_or_else(nothing)?;
        Ok(Part::new(&self.0, focused).into())
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider
)]
struct Part {
    view: Shared,
    id: u32,
}

impl Part {
    fn new(view: &Shared, id: u32) -> Self {
        Self {
            view: Arc::clone(view),
            id,
        }
    }

    /// Reads the element, unless it is no longer there.
    fn read<T>(&self, value: impl FnOnce(&View, &Element) -> T) -> Result<T> {
        let view = look(&self.view);
        let mut elements = view.elements.iter();
        let element = elements.find(|element| element.id == self.id);
        element
            .map(|element| value(&view, element))
            .ok_or_else(gone)
    }
}

impl IRawElementProviderSimple_Impl for Part_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(options())
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let button = self.read(|_, element| element.role == Role::Button)?;
        if !button || pattern != UIA_InvokePatternId {
            return Err(nothing());
        }
        let provider: IInvokeProvider = Part::new(&self.view, self.id).into();
        provider.cast()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.read(|view, element| {
            let button = element.role == Role::Button;
            match property {
                UIA_NamePropertyId => VARIANT::from(BSTR::from(element.name.as_str())),
                UIA_ControlTypePropertyId => VARIANT::from(if button {
                    UIA_ButtonControlTypeId.0
                } else {
                    UIA_TextControlTypeId.0
                }),
                UIA_IsControlElementPropertyId => VARIANT::from(true),
                UIA_IsKeyboardFocusablePropertyId => VARIANT::from(button),
                UIA_HasKeyboardFocusPropertyId => VARIANT::from(view.focused == Some(self.id)),
                _ => VARIANT::default(),
            }
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(nothing())
    }
}

impl IRawElementProviderFragment_Impl for Part_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if direction == NavigateDirection_Parent {
            return Ok(Root(Arc::clone(&self.view)).into());
        }
        let view = look(&self.view);
        let mut elements = view.elements.iter();
        let index = elements.position(|element| element.id == self.id);
        let index = index.ok_or_else(gone)?;
        let sibling = match direction {
            NavigateDirection_NextSibling => Some(index + 1),
            NavigateDirection_PreviousSibling => index.checked_sub(1),
            _ => None,
        };
        let sibling = sibling.and_then(|index| view.elements.get(index));
        Ok(Part::new(&self.view, sibling.ok_or_else(nothing)?.id).into())
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Asks Windows to add the identity of the window.
        const APPEND: i32 = 3;
        let numbers = [APPEND, self.id as i32];
        // SAFETY: the array has room for both numbers, whose type is the
        // announced one. The caller releases it.
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, numbers.len() as u32);
            if array.is_null() {
                return Err(gone());
            }
            for (index, number) in numbers.iter().enumerate() {
                SafeArrayPutElement(array, &(index as i32), (&raw const *number).cast())?;
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.read(|view, element| {
            let pixels = |units: f32| f64::from(units * view.scale);
            UiaRect {
                left: f64::from(view.origin.0) + pixels(element.area.left),
                top: f64::from(view.origin.1) + pixels(element.area.top),
                width: pixels(element.area.width),
                height: pixels(element.area.height),
            }
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        push(look(&self.view).window, Notice::FocusOn(self.id));
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(Arc::clone(&self.view)).into())
    }
}

impl IInvokeProvider_Impl for Part_Impl {
    fn Invoke(&self) -> Result<()> {
        // Answered before it happens, as UI Automation asks.
        push(look(&self.view).window, Notice::Activate(self.id));
        Ok(())
    }
}

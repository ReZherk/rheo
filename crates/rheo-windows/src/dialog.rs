use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_INFORMATION_ICON, TD_WARNING_ICON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_SIZE_TO_CONTENT, TaskDialogIndirect,
};

use crate::wide;

/// The first button. Windows uses the lower numbers for its own.
const FIRST: i32 = 100;

/// Something to ask with a window of Windows itself. The program needs a
/// manifest that asks for version 6 of the common controls.
#[derive(Debug, Clone, Copy)]
pub struct Question<'a> {
    /// Name of the window.
    pub title: &'a str,
    /// What is asked, in a line.
    pub heading: &'a str,
    /// The details.
    pub text: &'a str,
    /// What can be answered. Enter chooses the first one.
    pub buttons: &'a [&'a str],
    /// Something that can be marked besides, not marked at first.
    pub mark: Option<&'a str>,
    /// Something went wrong.
    pub warning: bool,
}

impl Question<'_> {
    /// Waits for the answer: the button, if it was not closed, and the mark.
    pub fn ask(&self) -> io::Result<(Option<usize>, bool)> {
        let (title, heading, text) = (wide(self.title), wide(self.heading), wide(self.text));
        let mark = self.mark.map(wide);
        let names: Vec<Vec<u16>> = self.buttons.iter().map(|name| wide(name)).collect();
        let button = |(index, name): (usize, &Vec<u16>)| TASKDIALOG_BUTTON {
            nButtonID: FIRST + index as i32,
            pszButtonText: name.as_ptr(),
        };
        let buttons: Vec<TASKDIALOG_BUTTON> = names.iter().enumerate().map(button).collect();
        let icon = if self.warning {
            TD_WARNING_ICON
        } else {
            TD_INFORMATION_ICON
        };
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
            pszWindowTitle: title.as_ptr(),
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: icon },
            pszMainInstruction: heading.as_ptr(),
            pszContent: text.as_ptr(),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: FIRST,
            pszVerificationText: mark.as_ref().map_or(null(), |mark| mark.as_ptr()),
            ..Default::default()
        };
        let (mut chosen, mut marked) = (0, 0);
        // SAFETY: everything that `config` points to outlives the call, and the
        // results are live locals.
        let result = unsafe { TaskDialogIndirect(&config, &mut chosen, null_mut(), &mut marked) };
        if result < 0 {
            return Err(io::Error::from_raw_os_error(result));
        }
        let chosen = usize::try_from(chosen - FIRST).ok();
        let chosen = chosen.filter(|index| *index < self.buttons.len());
        Ok((chosen, marked != 0))
    }
}
